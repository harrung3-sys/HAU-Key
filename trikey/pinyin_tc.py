"""Pinyin -> Traditional Chinese input engine with fast dictionary & phrase support."""

from __future__ import annotations

import json
import re
from collections import defaultdict
from pathlib import Path

from trikey.config import DATA_DIR

DICT_PATH = DATA_DIR / "pinyin_tc.json"

# High-frequency Traditional Chinese characters & phrases prioritized at index 0..N
PRIORITY_ENTRIES: dict[str, list[str]] = {
    "a": ["啊", "阿", "呀"],
    "ai": ["愛", "哀", "唉", "矮"],
    "an": ["安", "按", "案", "暗", "岸"],
    "ba": ["吧", "把", "爸", "八"],
    "bai": ["白", "百", "擺", "拜"],
    "ban": ["班", "半", "辦", "版"],
    "bang": ["幫", "棒", "綁"],
    "bao": ["包", "保", "報", "抱"],
    "bei": ["被", "北", "杯", "背"],
    "ben": ["本", "笨", "奔"],
    "bi": ["比", "筆", "必", "鼻"],
    "bian": ["邊", "變", "便", "遍"],
    "biao": ["表", "標"],
    "bie": ["別"],
    "bing": ["並", "病", "冰", "兵"],
    "bu": ["不", "步", "部", "布"],
    "ca": ["擦"],
    "cai": ["才", "菜", "猜", "財"],
    "can": ["參", "餐"],
    "cao": ["草", "操"],
    "ce": ["測", "冊"],
    "cha": ["茶", "差", "查", "插"],
    "chang": ["常", "長", "場", "唱"],
    "chao": ["超", "朝", "吵"],
    "che": ["車", "徹"],
    "chen": ["陳", "趁"],
    "cheng": ["成", "城", "程", "稱"],
    "chi": ["吃", "遲", "持", "尺"],
    "chong": ["重", "充", "衝"],
    "chou": ["抽", "臭"],
    "chu": ["出", "處", "初", "除"],
    "chuan": ["穿", "傳", "船"],
    "chuang": ["窗", "床", "創"],
    "chui": ["吹"],
    "chun": ["春", "純"],
    "ci": ["次", "詞", "此"],
    "cong": ["從", "聰"],
    "cu": ["粗", "促"],
    "cun": ["存", "村", "寸"],
    "cuo": ["錯", "措"],
    "da": ["大", "打", "答", "達"],
    "dai": ["帶", "代", "待", "戴"],
    "dan": ["但", "單", "蛋", "淡"],
    "dang": ["當", "黨", "擋"],
    "dao": ["到", "道", "倒", "刀"],
    "de": ["的", "地", "得", "德"],
    "deng": ["等", "燈", "登"],
    "di": ["第", "低", "底", "地", "弟"],
    "dian": ["點", "電", "店", "典"],
    "diao": ["掉", "調", "釣"],
    "die": ["跌", "爹"],
    "ding": ["定", "訂", "頂"],
    "dong": ["東", "動", "懂", "冬"],
    "dou": ["都", "豆", "斗"],
    "du": ["讀", "度", "獨", "毒"],
    "duan": ["短", "段", "斷"],
    "dui": ["對", "隊"],
    "dun": ["頓", "盾"],
    "duo": ["多", "朵", "躲"],
    "e": ["餓", "惡", "額"],
    "en": ["嗯", "恩"],
    "er": ["而", "二", "耳", "兒"],
    "fa": ["發", "法", "罰"],
    "fan": ["飯", "反", "繁", "翻"],
    "fang": ["放", "方", "房", "防"],
    "fei": ["飛", "非", "費", "肥"],
    "fen": ["分", "份", "粉"],
    "feng": ["風", "封", "豐"],
    "fu": ["服", "福", "付", "父", "複"],
    "gai": ["該", "改", "蓋"],
    "gan": ["感", "幹", "敢", "趕"],
    "gang": ["剛", "鋼", "港"],
    "gao": ["高", "告", "搞"],
    "ge": ["個", "各", "歌", "哥"],
    "gei": ["給"],
    "gen": ["跟", "根"],
    "geng": ["更", "耕"],
    "gong": ["工", "公", "共", "功"],
    "gou": ["夠", "狗", "購"],
    "gu": ["古", "故", "顧", "鼓"],
    "gua": ["掛", "瓜", "刮"],
    "guai": ["怪", "乖"],
    "guan": ["關", "管", "觀", "館"],
    "guang": ["光", "廣"],
    "gui": ["貴", "鬼", "規", "歸"],
    "guo": ["國", "過", "果"],
    "ha": ["哈"],
    "hai": ["還", "海", "害", "孩"],
    "han": ["漢", "寒", "喊", "含"],
    "hang": ["行", "航"],
    "hao": ["好", "號", "毫"],
    "he": ["和", "喝", "合", "河"],
    "hei": ["黑"],
    "hen": ["很", "恨"],
    "heng": ["橫", "哼"],
    "hong": ["紅", "洪", "宏"],
    "hou": ["後", "候", "厚"],
    "hu": ["呼", "互", "護", "湖"],
    "hua": ["話", "花", "畫", "華"],
    "huai": ["壞", "懷"],
    "huan": ["歡", "換", "還", "環"],
    "huang": ["黃", "慌", "皇"],
    "hui": ["會", "回", "灰", "匯"],
    "hun": ["婚", "混"],
    "huo": ["火", "或", "活", "貨"],
    "ji": ["幾", "機", "記", "己", "級", "極"],
    "jia": ["家", "加", "假", "價"],
    "jian": ["見", "間", "件", "簡", "建"],
    "jiang": ["講", "將", "江", "獎"],
    "jiao": ["叫", "教", "交", "腳", "覺"],
    "jie": ["接", "節", "姐", "借", "結"],
    "jin": ["進", "今", "近", "金", "緊"],
    "jing": ["經", "京", "精", "靜", "鏡"],
    "jiu": ["就", "九", "久", "酒", "舊"],
    "ju": ["句", "舉", "具", "局"],
    "juan": ["卷", "捐"],
    "jue": ["覺", "決", "絕"],
    "jun": ["軍", "均", "君"],
    "ka": ["卡", "咖"],
    "kai": ["開", "凱"],
    "kan": ["看", "砍", "刊"],
    "kang": ["康", "抗"],
    "kao": ["考", "靠", "烤"],
    "ke": ["可", "客", "課", "科", "克"],
    "ken": ["肯"],
    "kong": ["空", "恐", "控"],
    "kou": ["口", "扣"],
    "ku": ["哭", "苦", "酷", "庫"],
    "kua": ["誇", "跨"],
    "kuai": ["快", "塊", "筷"],
    "kuan": ["寬", "款"],
    "kuang": ["況", "框", "狂"],
    "kui": ["虧", "愧"],
    "kun": ["困", "昆"],
    "kuo": ["擴", "闊"],
    "la": ["啦", "拉", "辣"],
    "lai": ["來", "賴"],
    "lan": ["藍", "懶", "爛", "欄"],
    "lang": ["浪", "狼", "朗"],
    "lao": ["老", "勞", "撈"],
    "le": ["了", "樂"],
    "lei": ["累", "類", "雷", "淚"],
    "leng": ["冷"],
    "li": ["裡", "裏", "力", "理", "離", "禮"],
    "lian": ["臉", "連", "練", "聯"],
    "liang": ["兩", "亮", "量", "涼"],
    "liao": ["聊", "料", "瞭"],
    "lie": ["列", "烈", "裂"],
    "lin": ["林", "臨", "鄰"],
    "ling": ["零", "領", "另", "靈"],
    "liu": ["六", "留", "流", "劉"],
    "long": ["龍", "籠"],
    "lou": ["樓", "漏"],
    "lu": ["路", "錄", "綠", "陸"],
    "luan": ["亂"],
    "lun": ["論", "輪"],
    "luo": ["落", "羅", "絡"],
    "lv": ["綠", "旅", "律", "率"],
    "ma": ["嗎", "媽", "馬", "碼"],
    "mai": ["買", "賣", "麥"],
    "man": ["慢", "滿", "曼"],
    "mang": ["忙", "盲"],
    "mao": ["貓", "毛", "帽", "冒"],
    "me": ["麼"],
    "mei": ["沒", "美", "每", "妹"],
    "men": ["們", "門", "悶"],
    "meng": ["夢", "猛", "蒙"],
    "mi": ["米", "密", "迷", "秘"],
    "mian": ["面", "麵", "免", "棉"],
    "miao": ["秒", "妙", "描"],
    "mie": ["滅"],
    "min": ["民", "敏"],
    "ming": ["明", "名", "命"],
    "mo": ["摸", "末", "模", "墨"],
    "mou": ["某"],
    "mu": ["母", "目", "木", "幕"],
    "na": ["那", "哪", "拿", "納"],
    "nai": ["奶", "耐", "乃"],
    "nan": ["男", "南", "難"],
    "nang": ["囊"],
    "nao": ["腦", "鬧"],
    "ne": ["呢"],
    "nei": ["內"],
    "nen": ["嫩"],
    "neng": ["能"],
    "ni": ["你", "妳", "泥", "尼", "擬"],
    "nian": ["年", "念", "唸"],
    "niang": ["娘"],
    "niao": ["鳥"],
    "nie": ["捏"],
    "nin": ["您"],
    "ning": ["寧", "凝"],
    "niu": ["牛", "扭"],
    "nong": ["農", "弄", "濃"],
    "nu": ["努", "怒"],
    "nuan": ["暖"],
    "nuo": ["諾", "挪"],
    "nv": ["女"],
    "o": ["哦", "喔"],
    "ou": ["歐", "偶"],
    "pa": ["怕", "爬", "趴"],
    "pai": ["拍", "排", "派", "牌"],
    "pan": ["盤", "判", "盼"],
    "pang": ["旁", "胖"],
    "pao": ["跑", "泡", "拋"],
    "pei": ["陪", "配", "賠"],
    "pen": ["噴", "盆"],
    "peng": ["朋", "碰", "捧"],
    "pi": ["皮", "批", "啤", "疲"],
    "pian": ["片", "便", "偏", "騙"],
    "piao": ["票", "漂", "飄"],
    "pie": ["撇"],
    "pin": ["品", "拼", "貧"],
    "ping": ["平", "評", "瓶", "憑"],
    "po": ["破", "婆", "迫"],
    "pou": ["剖"],
    "pu": ["普", "鋪", "僕"],
    "qi": ["七", "起", "期", "氣", "奇", "其"],
    "qia": ["恰", "卡"],
    "qian": ["錢", "前", "千", "簽", "欠"],
    "qiang": ["強", "搶", "牆", "槍"],
    "qiao": ["橋", "敲", "巧", "悄"],
    "qie": ["切", "且"],
    "qin": ["親", "琴", "勤"],
    "qing": ["請", "清", "情", "輕", "晴"],
    "qiong": ["窮"],
    "qiu": ["球", "求", "秋"],
    "qu": ["去", "取", "區", "趣"],
    "quan": ["全", "權", "圈", "勸"],
    "que": ["卻", "缺", "確"],
    "qun": ["群", "裙"],
    "ran": ["然", "燃", "染"],
    "rang": ["讓"],
    "rao": ["繞", "擾"],
    "re": ["熱"],
    "ren": ["人", "認", "任", "忍"],
    "reng": ["扔", "仍"],
    "ri": ["日"],
    "rong": ["容", "融", "榮"],
    "rou": ["肉", "柔"],
    "ru": ["如", "入", "乳"],
    "ruan": ["軟", "阮"],
    "rui": ["瑞", "銳"],
    "run": ["潤"],
    "ruo": ["若", "弱"],
    "sa": ["灑", "撒"],
    "sai": ["賽", "塞"],
    "san": ["三", "散", "傘"],
    "sang": ["喪", "桑"],
    "sao": ["掃", "嫂"],
    "se": ["色", "澀"],
    "sen": ["森"],
    "sha": ["殺", "沙", "傻"],
    "shai": ["曬"],
    "shan": ["山", "刪", "善", "閃"],
    "shang": ["上", "商", "傷", "賞"],
    "shao": ["少", "燒", "紹"],
    "she": ["設", "社", "捨", "舌"],
    "shei": ["誰"],
    "shen": ["什", "神", "深", "身", "審"],
    "sheng": ["生", "聲", "省", "勝", "剩"],
    "shi": ["是", "時", "事", "十", "使", "實", "師", "識"],
    "shou": ["手", "收", "受", "首", "瘦"],
    "shu": ["書", "數", "輸", "熟", "樹", "鼠"],
    "shua": ["刷", "耍"],
    "shuai": ["帥", "摔"],
    "shuan": ["栓"],
    "shuang": ["雙", "爽"],
    "shui": ["水", "誰", "睡", "稅"],
    "shun": ["順"],
    "shuo": ["說", "碩"],
    "si": ["四", "死", "思", "私", "司"],
    "song": ["送", "松", "鬆", "宋"],
    "sou": ["搜"],
    "su": ["訴", "速", "素", "蘇"],
    "suan": ["算", "酸"],
    "sui": ["歲", "隨", "碎", "雖"],
    "sun": ["孫", "損"],
    "suo": ["所", "鎖", "縮"],
    "ta": ["他", "她", "它", "踏", "塔"],
    "tai": ["台", "臺", "太", "態", "抬"],
    "tan": ["談", "彈", "探", "嘆"],
    "tang": ["湯", "糖", "躺", "堂"],
    "tao": ["套", "討", "逃", "桃"],
    "te": ["特"],
    "teng": ["疼", "騰"],
    "ti": ["體", "提", "題", "替", "踢"],
    "tian": ["天", "甜", "填", "田"],
    "tiao": ["條", "跳", "挑", "調"],
    "tie": ["貼", "鐵"],
    "ting": ["聽", "停", "挺", "廳"],
    "tong": ["同", "通", "痛", "統", "童"],
    "tou": ["頭", "偷", "投", "透"],
    "tu": ["圖", "土", "突", "塗"],
    "tuan": ["團"],
    "tui": ["推", "退", "腿"],
    "tun": ["吞"],
    "tuo": ["脫", "拖", "托"],
    "wa": ["哇", "挖", "瓦"],
    "wai": ["外", "歪"],
    "wan": ["完", "玩", "晚", "萬", "灣", "碗"],
    "wang": ["網", "忘", "望", "王", "往"],
    "wei": ["為", "位", "微", "維", "味", "圍"],
    "wen": ["問", "文", "聞", "溫", "穩"],
    "wo": ["我", "握", "臥"],
    "wu": ["無", "五", "物", "務", "屋", "誤"],
    "xi": ["洗", "喜", "西", "習", "吸", "息", "戲"],
    "xia": ["下", "夏", "嚇", "狹"],
    "xian": ["先", "現", "線", "顯", "限", "鮮"],
    "xiang": ["想", "向", "像", "香", "響", "相"],
    "xiao": ["小", "笑", "校", "消", "效"],
    "xie": ["謝", "寫", "些", "鞋", "協"],
    "xin": ["新", "心", "信", "辛"],
    "xing": ["行", "星", "姓", "性", "興", "幸"],
    "xiong": ["兄", "胸", "雄"],
    "xiu": ["修", "休", "秀"],
    "xu": ["需", "許", "續", "序", "須"],
    "xuan": ["選", "宣", "旋"],
    "xue": ["學", "雪", "血"],
    "xun": ["訊", "尋", "訓", "巡"],
    "ya": ["呀", "壓", "牙", "亞"],
    "yan": ["眼", "言", "嚴", "研", "演", "煙"],
    "yang": ["樣", "養", "陽", "洋", "羊"],
    "yao": ["要", "藥", "咬", "腰", "搖"],
    "ye": ["也", "夜", "業", "葉", "爺"],
    "yi": ["一", "以", "已", "意", "醫", "衣", "易", "議"],
    "yin": ["因", "音", "銀", "引", "印"],
    "ying": ["應", "英", "影", "迎", "營"],
    "yong": ["用", "永", "勇", "擁"],
    "you": ["有", "又", "右", "友", "由", "游", "油"],
    "yu": ["於", "語", "雨", "魚", "與", "預", "遇"],
    "yuan": ["元", "遠", "原", "園", "願", "員"],
    "yue": ["月", "越", "約", "閱", "樂"],
    "yun": ["雲", "運", "允", "暈"],
    "za": ["雜", "砸"],
    "zai": ["在", "再", "載"],
    "zan": ["暫", "贊", "讚"],
    "zao": ["早", "造", "遭", "澡"],
    "ze": ["則", "責", "擇"],
    "zen": ["怎"],
    "zeng": ["增", "曾"],
    "zha": ["炸", "扎", "查"],
    "zhai": ["摘", "窄", "債"],
    "zhan": ["站", "戰", "展", "佔"],
    "zhang": ["張", "長", "章", "漲", "帳"],
    "zhao": ["找", "著", "照", "招"],
    "zhe": ["這", "著", "者", "折"],
    "zhen": ["真", "針", "震", "陣"],
    "zheng": ["正", "整", "證", "政", "爭"],
    "zhi": ["只", "知", "之", "直", "指", "紙", "止", "制"],
    "zhong": ["中", "種", "重", "鐘", "終"],
    "zhou": ["週", "周", "洲", "粥"],
    "zhu": ["主", "住", "助", "注", "祝", "煮", "豬"],
    "zhua": ["抓"],
    "zhuan": ["轉", "專", "賺"],
    "zhuang": ["裝", "狀", "撞"],
    "zhui": ["追"],
    "zhun": ["準"],
    "zhuo": ["桌", "捉"],
    "zi": ["字", "自", "子", "資", "紫"],
    "zong": ["總", "縱", "宗"],
    "zou": ["走", "奏"],
    "zu": ["組", "足", "租", "族", "祖"],
    "zuan": ["鑽"],
    "zui": ["最", "嘴", "醉"],
    "zun": ["尊", "遵"],
    "zuo": ["做", "作", "坐", "左", "座"],
    # Common multi-syllable Traditional Chinese phrases
    "nihao": ["你好", "妳好"],
    "xiexie": ["謝謝"],
    "buhaoyisi": ["不好意思"],
    "duibuqi": ["對不起"],
    "meiguanxi": ["沒關係"],
    "zaijian": ["再見"],
    "zaoshanghao": ["早上好"],
    "zaoan": ["早安"],
    "wuan": ["午安"],
    "wanan": ["晚安"],
    "wanshanghao": ["晚上好"],
    "taiwan": ["台灣", "臺灣"],
    "taibei": ["台北", "臺北"],
    "zhongguo": ["中國"],
    "yuenan": ["越南"],
    "yingwen": ["英文"],
    "zhongwen": ["中文"],
    "fanti": ["繁體"],
    "fantizhongwen": ["繁體中文"],
    "kafei": ["咖啡"],
    "laoban": ["老闆"],
    "diannao": ["電腦"],
    "shouji": ["手機"],
    "gongzuo": ["工作"],
    "xuexi": ["學習"],
    "xihuan": ["喜歡"],
    "zhidao": ["知道"],
    "shenme": ["什麼"],
    "weishenme": ["為什麼"],
    "zenme": ["怎麼"],
    "zenmeyang": ["怎麼樣"],
    "keyi": ["可以"],
    "meiyou": ["沒有"],
    "xianzai": ["現在"],
    "jintian": ["今天"],
    "mingtian": ["明天"],
    "zuotian": ["昨天"],
    "pengyou": ["朋友"],
    "jiaren": ["家人"],
    "kuaile": ["快樂"],
    "shengrikuaile": ["生日快樂"],
    "woaini": ["我愛你"],
    "jiayou": ["加油"],
    "haode": ["好的"],
    "wenti": ["問題"],
    "meiwenti": ["沒問題"],
    "xiexieni": ["謝謝你"],
    "bukeqi": ["不客氣"],
    "qingwen": ["請問"],
    "duoshaoqian": ["多少錢"],
    "haochi": ["好吃"],
    "haoting": ["好聽"],
    "piaoliang": ["漂亮"],
    "kaixin": ["開心"],
    "xinku": ["辛苦"],
}


def _strip_tone(py: str) -> str:
    table = str.maketrans(
        "āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜü",
        "aaaaeeeeiiiioooouuuuvvvvv",
    )
    return re.sub(r"[^a-z]", "", py.lower().translate(table))


def build_dictionary(output_path: Path = DICT_PATH) -> dict[str, list[str]]:
    """Build Pinyin -> Traditional Chinese dictionary JSON from pypinyin + opencc."""
    import jieba
    import math
    from opencc import OpenCC
    from pypinyin import Style, lazy_pinyin
    from pypinyin.pinyin_dict import pinyin_dict as PINYIN_DICT
    from wordfreq import word_frequency

    cc = OpenCC("s2tw")
    buckets: dict[str, list[str]] = defaultdict(list)
    seen: dict[str, set[str]] = defaultdict(set)
    word_scores: dict[str, int] = {}

    def freq_of(tc_text: str) -> float:
        return word_frequency(tc_text, "zh")

    def set_score(tc_text: str, score: int) -> None:
        if score > word_scores.get(tc_text, 0):
            word_scores[tc_text] = min(100, max(1, score))

    def add(py: str, text: str) -> None:
        if not py or not text:
            return
        if text not in seen[py]:
            seen[py].add(text)
            buckets[py].append(text)

    # 1. Curated high-frequency entries first
    for py, words in PRIORITY_ENTRIES.items():
        for idx_w, w in enumerate(words):
            add(py, w)
            set_score(w, 55 - min(idx_w * 3, 15))

    # 2. Load jieba's 349,000+ real-world Chinese words with exact corpus frequencies!
    jieba_dict_path = Path(jieba.__file__).with_name("dict.txt")
    jieba_words: list[tuple[int, str]] = []
    if jieba_dict_path.exists():
        for line in jieba_dict_path.read_text(encoding="utf-8").splitlines():
            parts = line.split()
            if len(parts) >= 2:
                w = parts[0]
                if all("\u4e00" <= c <= "\u9fff" for c in w):
                    try:
                        cnt = int(parts[1])
                        tc_w = cc.convert(w)
                        if cnt >= 10:
                            set_score(tc_w, int(round(math.log10(cnt) * 10)))
                        if 2 <= len(w) <= 6 and cnt >= 200:
                            jieba_words.append((cnt, w))
                    except ValueError:
                        pass
    jieba_words.sort(key=lambda x: x[0], reverse=True)

    abbr_buckets: dict[str, list[str]] = defaultdict(list)
    abbr_seen: dict[str, set[str]] = defaultdict(set)

    def add_abbr(abbr: str, text: str) -> None:
        if len(abbr) >= 2 and text not in abbr_seen[abbr]:
            abbr_seen[abbr].add(text)
            abbr_buckets[abbr].append(text)

    priority_abbrs = {
        "nh": ["你好", "妳好"],
        "xx": ["謝謝"],
        "bhys": ["不好意思"],
        "dbq": ["對不起"],
        "mgx": ["沒關係"],
        "zj": ["再見"],
        "zsh": ["早上好"],
        "za": ["早安"],
        "wa": ["晚安", "午安"],
        "wsh": ["晚上好"],
        "tw": ["台灣", "臺灣"],
        "tb": ["台北", "臺北"],
        "zg": ["中國"],
        "yn": ["越南"],
        "yw": ["英文"],
        "zw": ["中文"],
        "ft": ["繁體"],
        "ftzw": ["繁體中文"],
        "kf": ["咖啡"],
        "lb": ["老闆"],
        "dn": ["電腦"],
        "sj": ["手機", "時間", "世界"],
        "gz": ["工作"],
        "xxi": ["學習"],
        "xh": ["喜歡"],
        "zd": ["知道"],
        "sm": ["什麼"],
        "wsm": ["為什麼"],
        "zm": ["怎麼"],
        "zmy": ["怎麼樣"],
        "ky": ["可以"],
        "my": ["沒有"],
        "xz": ["現在"],
        "jt": ["今天"],
        "mt": ["明天"],
        "zt": ["昨天"],
        "py": ["朋友"],
        "jr": ["家人"],
        "kl": ["快樂"],
        "srkl": ["生日快樂"],
        "wan": ["我愛你"],
        "jy": ["加油"],
        "hd": ["好的"],
        "wt": ["問題"],
        "mwt": ["沒問題"],
        "xxn": ["謝謝你"],
        "bkq": ["不客氣"],
        "qw": ["請問"],
        "dsq": ["多少錢"],
        "hc": ["好吃"],
        "ht": ["好聽"],
        "pl": ["漂亮"],
        "kx": ["開心"],
        "xk": ["辛苦"],
    }
    for ab, words in priority_abbrs.items():
        for w in words:
            add_abbr(ab, w)

    for _, w in jieba_words[:45000]:
        tc_w = cc.convert(w)
        pys = [_strip_tone(s) for s in lazy_pinyin(w, style=Style.NORMAL)]
        if all(pys):
            full_py = "".join(pys)
            if 2 <= len(full_py) <= 24 and len(buckets[full_py]) < 15:
                add(full_py, tc_w)
            ab = "".join(p[0] for p in pys)
            if len(abbr_buckets[ab]) < 15:
                add_abbr(ab, tc_w)

    # 3. Single characters: primary reading first, sorted by Traditional Chinese wordfreq!
    primary_chars: list[tuple[float, int, str, str]] = []
    secondary_chars: list[tuple[float, int, str, str]] = []
    for codepoint, pys in PINYIN_DICT.items():
        ch = chr(codepoint)
        if not ("\u4e00" <= ch <= "\u9fff"):
            continue
        tc_ch = cc.convert(ch)
        f = freq_of(tc_ch)
        raw_list = [_strip_tone(r) for r in pys.split(",")]
        prim = _strip_tone(lazy_pinyin(ch, style=Style.NORMAL)[0])
        for idx_r, py in enumerate(raw_list):
            if not py:
                continue
            if py == prim or idx_r == 0:
                primary_chars.append((f, 0, py, tc_ch))
            else:
                secondary_chars.append((f * 0.1, 1, py, tc_ch))

    primary_chars.sort(key=lambda x: -x[0])
    secondary_chars.sort(key=lambda x: -x[0])
    for _, _, py, tc_ch in primary_chars + secondary_chars:
        if len(buckets[py]) < 40:
            add(py, tc_ch)

    output_path.parent.mkdir(parents=True, exist_ok=True)
    result = dict(buckets)
    output_path.write_text(
        json.dumps(result, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )
    abbr_path = output_path.with_name("pinyin_abbr.json")
    abbr_path.write_text(
        json.dumps(dict(abbr_buckets), ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )
    freq_path = output_path.with_name("pinyin_freq.json")
    freq_path.write_text(
        json.dumps(word_scores, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )
    return result


def load_dictionary(dict_path: Path = DICT_PATH) -> dict[str, list[str]]:
    if not dict_path.exists():
        return build_dictionary(dict_path)
    return json.loads(dict_path.read_text(encoding="utf-8"))


class PinyinTCEngine:
    """Stateful Pinyin -> Traditional Chinese candidate engine."""

    PAGE_SIZE = 5

    def __init__(self, dict_path: Path = DICT_PATH) -> None:
        self._dict = load_dictionary(dict_path)
        self._all_keys = sorted(self._dict.keys())
        self.buffer: str = ""
        self.page: int = 0
        self._candidates: list[str] = []

    def reset(self) -> None:
        self.buffer = ""
        self.page = 0
        self._candidates = []

    @property
    def is_composing(self) -> bool:
        return bool(self.buffer)

    @property
    def total_pages(self) -> int:
        if not self._candidates:
            return 0
        return (len(self._candidates) + self.PAGE_SIZE - 1) // self.PAGE_SIZE

    def page_candidates(self) -> list[str]:
        start = self.page * self.PAGE_SIZE
        return self._candidates[start : start + self.PAGE_SIZE]

    def add_char(self, ch: str) -> None:
        self.buffer += ch.lower()
        self.page = 0
        self._update_candidates()

    def backspace(self) -> None:
        if self.buffer:
            self.buffer = self.buffer[:-1]
            self.page = 0
            self._update_candidates()

    def next_page(self) -> bool:
        if self.page + 1 < self.total_pages:
            self.page += 1
            return True
        return False

    def prev_page(self) -> bool:
        if self.page > 0:
            self.page -= 1
            return True
        return False

    def select(self, index_in_page: int) -> str | None:
        cands = self.page_candidates()
        if 0 <= index_in_page < len(cands):
            chosen = cands[index_in_page]
            self.reset()
            return chosen
        return None

    def _update_candidates(self) -> None:
        q = self.buffer
        if not q:
            self._candidates = []
            return

        results: list[str] = []
        seen: set[str] = set()

        def push(items: list[str]) -> None:
            for item in items:
                if item not in seen:
                    seen.add(item)
                    results.append(item)

        # 1. Exact match
        if q in self._dict:
            push(self._dict[q])

        # 2. Longest-prefix syllable segmentation fallback (e.g. "ni" part of "nihao...")
        if len(results) < 15:
            for end in range(len(q) - 1, 0, -1):
                prefix = q[:end]
                if prefix in self._dict:
                    push(self._dict[prefix][:10])
                    break

        # 3. Prefix autocomplete for partial pinyin (e.g. "taiw" -> "taiwan")
        if len(results) < 15 and len(q) >= 2:
            import bisect

            idx = bisect.bisect_left(self._all_keys, q)
            checked = 0
            while idx < len(self._all_keys) and checked < 12:
                k = self._all_keys[idx]
                if not k.startswith(q):
                    break
                if k != q:
                    push(self._dict[k][:3])
                idx += 1
                checked += 1

        self._candidates = results[:45]
