"""Unit tests for Vietnamese Telex engine."""

import unittest

from trikey.telex import TelexEngine


def type_word(word: str) -> str:
    eng = TelexEngine()
    buf = ""
    for ch in word:
        handled, bs, rep = eng.process_char(ch)
        if handled:
            if bs:
                buf = buf[:-bs]
            buf += rep
        else:
            buf += ch
    return buf


class TestTelexEngine(unittest.TestCase):
    def test_basic_vowels_and_dd(self) -> None:
        self.assertEqual(type_word("vieetj"), "việt")
        self.assertEqual(type_word("Vieetj"), "Việt")
        self.assertEqual(type_word("ddi"), "đi")
        self.assertEqual(type_word("Ddi"), "Đi")
        self.assertEqual(type_word("DDi"), "Đi")
        self.assertEqual(type_word("tieengs"), "tiếng")
        self.assertEqual(type_word("nguwowif"), "người")
        self.assertEqual(type_word("dduwowcj"), "được")
        self.assertEqual(type_word("dduocwj"), "được")

    def test_tone_placement(self) -> None:
        self.assertEqual(type_word("hoaf"), "hoà")
        self.assertEqual(type_word("hoanf"), "hoàn")
        self.assertEqual(type_word("quas"), "quá")
        self.assertEqual(type_word("giaf"), "già")
        self.assertEqual(type_word("gif"), "gì")
        self.assertEqual(type_word("hieeus"), "hiếu")
        self.assertEqual(type_word("thuyr"), "thuỷ")

    def test_undo_and_z_remove_tone(self) -> None:
        self.assertEqual(type_word("aaa"), "aa")
        self.assertEqual(type_word("ddd"), "dd")
        self.assertEqual(type_word("ass"), "as")
        self.assertEqual(type_word("asz"), "a")
        self.assertEqual(type_word("w"), "ư")


if __name__ == "__main__":
    unittest.main()
