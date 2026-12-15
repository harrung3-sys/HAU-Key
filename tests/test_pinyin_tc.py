"""Unit tests for Pinyin -> Traditional Chinese engine."""

import unittest

from trikey.pinyin_tc import PinyinTCEngine


class TestPinyinTCEngine(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = PinyinTCEngine()

    def setUp(self) -> None:
        self.engine.reset()

    def test_exact_phrase_and_char(self) -> None:
        for ch in "nihao":
            self.engine.add_char(ch)
        cands = self.engine.page_candidates()
        self.assertTrue(cands)
        self.assertEqual(cands[0], "你好")

        chosen = self.engine.select(0)
        self.assertEqual(chosen, "你好")
        self.assertFalse(self.engine.is_composing)

    def test_traditional_characters(self) -> None:
        for ch in "taiwan":
            self.engine.add_char(ch)
        self.assertIn("台灣", self.engine.page_candidates())

        self.engine.reset()
        for ch in "xiexie":
            self.engine.add_char(ch)
        self.assertEqual(self.engine.page_candidates()[0], "謝謝")

    def test_pagination_and_backspace(self) -> None:
        for ch in "shi":
            self.engine.add_char(ch)
        p0 = self.engine.page_candidates()
        self.assertEqual(len(p0), 5)
        self.assertTrue(self.engine.next_page())
        p1 = self.engine.page_candidates()
        self.assertNotEqual(p0, p1)
        self.assertTrue(self.engine.prev_page())
        self.assertEqual(self.engine.page_candidates(), p0)

        self.engine.backspace()
        self.assertEqual(self.engine.buffer, "sh")


if __name__ == "__main__":
    unittest.main()
