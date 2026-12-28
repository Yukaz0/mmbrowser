#!/usr/bin/env python3
import unittest
import sys
import os

sys.path.insert(0, os.path.dirname(__file__))
import easylist_convert

class TestEasyListConvert(unittest.TestCase):
    def test_rx_basic_anchors_and_wildcards(self):
        # Domain anchor ||
        r = easylist_convert.rx("||example.com^")
        self.assertTrue(r.startswith("^[a-z][a-z0-9+.-]*://([^/?#]*\\.)?example\\.com"))
        self.assertTrue(r.endswith(easylist_convert.SEP))

        # Left anchor |
        r_left = easylist_convert.rx("|https://ad.com/")
        self.assertTrue(r_left.startswith("^https\\:\\/\\/ad\\.com\\/"))

        # Right anchor |
        r_right = easylist_convert.rx("banner.jpg|")
        self.assertTrue(r_right.endswith("banner\\.jpg$"))

        # Wildcard *
        r_wild = easylist_convert.rx("ad-*-banner")
        self.assertIn("ad-.*-banner", r_wild)

    def test_convert_block_and_exception_ordering(self):
        lines = [
            "! This is a comment",
            "[Adblock Plus 2.0]",
            "||blocked.example.com^",
            "@@||allowlisted.example.com^",
        ]
        rules, stats = easylist_convert.convert(lines)
        self.assertEqual(stats["lines"], 4)
        self.assertEqual(stats["block"], 1)
        self.assertEqual(stats["exception"], 1)
        self.assertEqual(len(rules), 2)

        self.assertEqual(rules[0]["action"]["type"], "block")
        self.assertIn("blocked", rules[0]["trigger"]["url-filter"])

        # WebKit cancels only the rules before an exception, so it must come last
        self.assertEqual(rules[1]["action"]["type"], "ignore-previous-rules")
        self.assertIn("allowlisted", rules[1]["trigger"]["url-filter"])

    def test_convert_elemhide_skipped(self):
        lines = [
            "example.com##.sponsor-ad",
            "domain.com#@#.whitelist-banner",
            "###global-banner",
        ]
        rules, stats = easylist_convert.convert(lines)
        self.assertEqual(stats["elemhide"], 3)
        self.assertEqual(len(rules), 0)

    def test_convert_options(self):
        lines = [
            "||analytics.com^$third-party",
            "||tracking.com^$~third-party",
            "||internal.com^$first-party",
            "||unsupported.com^$script,domain=example.com",
        ]
        rules, stats = easylist_convert.convert(lines)
        self.assertEqual(stats["options"], 1)
        self.assertEqual(len(rules), 3)

        # Check load-type
        self.assertEqual(rules[0]["trigger"]["load-type"], ["third-party"])
        self.assertEqual(rules[1]["trigger"]["load-type"], ["first-party"])
        self.assertEqual(rules[2]["trigger"]["load-type"], ["first-party"])

    def test_convert_generic_filter_skipped(self):
        lines = [
            "*",
            "http*",
        ]
        rules, stats = easylist_convert.convert(lines)
        self.assertGreaterEqual(stats["generic"], 1)

if __name__ == "__main__":
    unittest.main()
