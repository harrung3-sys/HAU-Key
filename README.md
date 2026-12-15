# HAU Key — Trilingual Windows IME (EN / VI Telex / 繁體中文 Pinyin)

**HAU Key** là bộ gõ nhẹ viết bằng **Rust** dành cho Windows, hỗ trợ gõ nhanh 3 ngôn ngữ chỉ với 1 tổ hợp phím tắt:

- **English (`EN`)** — Gõ trực tiếp (`Alt + E`)
- **Tiếng Việt (`VI`)** — Kiểu gõ **Telex** chuẩn UniKey, hỗ trợ `w → ư`, `ww → w` (`Alt + V`)
- **Tiếng Trung Phồn Thể (`繁`)** — Gõ **Pinyin** chuẩn Đài Loan (`s2tw`), hỗ trợ:
  - Gõ nguyên câu dài bằng Unigram Language Model (VD: `woshiyuenanren` → `我是越南人`)
  - Viết tắt chữ cái đầu Jianpin (VD: `nh` → `你好`, `tw` → `台灣`, `srkl` → `生日快樂`, `za` → `早安`)
  - Chọn từng cụm từ & tự học tần suất từ người dùng hay gõ

## Phím tắt nhanh
| Phím tắt | Chức năng |
| :--- | :--- |
| `Alt + E` | Chuyển sang tiếng Anh (`EN`) |
| `Alt + V` | Chuyển sang tiếng Việt Telex (`VI`) |
| `Alt + T` | Chuyển sang tiếng Trung Phồn Thể (`繁`) |
| `1–5` / `Space` | Chọn từ gợi ý tiếng Trung |
| `-` / `=` hoặc `↑` / `↓` | Chuyển trang gợi ý |

## Cấu trúc thư mục
- `trikey-rs/` — Mã nguồn chính bằng Rust (Win32 + GDI+ High-DPI, Low-level Keyboard Hook)
- `data/` — Bộ từ điển Pinyin → Phồn Thể (`pinyin_tc.json`, `pinyin_abbr.json`, `pinyin_freq.json`)
- `trikey/` — Script Python hỗ trợ xây dựng từ điển từ `jieba`, `pypinyin`, `opencc`, `wordfreq`
- `hau_key.ico` — Icon ứng dụng (HK)

## Build từ source (Windows)
```powershell
cd trikey-rs
cargo build --release
copy target\release\trikey.exe "..\HAU Key.exe"
```
