"""The pages a person installs from name one way: download in the browser, check, start the program itself.

A line that turns off the execution policy, takes the Mark-of-the-Web off a download or runs a download is what an
endpoint protection reads as an attack, and what Windows checks the mark for.
"""

import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGES = [
    "README.md",
    "docs/USAGE.md",
    ".github/release-notes.md",
    ".github/rolling-notes.md",
    "scripts/release-readme.md",
]
FORBIDDEN = [
    re.compile(pattern, re.IGNORECASE)
    for pattern in (
        r"-(ExecutionPolicy|ep|ex)\s+Bypass",
        r"\bUnblock-File\b",
        r"(^|[^\w-])(irm|iwr|Invoke-RestMethod|Invoke-WebRequest)\s[^\n]*\|\s*(iex|Invoke-Expression)(?![\w-])",
        r"\[scriptblock\]::Create\(\s*\(\s*(irm|iwr|Invoke-RestMethod|Invoke-WebRequest)(?![\w-])",
    )
]


def findings(text):
    return [line for line in text.splitlines() if any(p.search(line) for p in FORBIDDEN)]


class InstallPages(unittest.TestCase):
    def test_no_page_names_a_forbidden_line(self):
        for page in PAGES:
            self.assertEqual(findings((ROOT / page).read_text(encoding="utf-8")), [], page)

    def test_the_pages_that_install_name_the_check_and_the_start(self):
        for page in PAGES:
            if page != "docs/USAGE.md":
                text = (ROOT / page).read_text(encoding="utf-8")
                self.assertIn("Get-FileHash", text, page)
                self.assertIn("pult.exe install", text, page)

    def test_the_lines_the_pages_had_are_found(self):
        for line in (
            r"powershell -NoProfile -ExecutionPolicy Bypass -File .\\install.ps1",
            r"Unblock-File .\\pult-windows-x86_64.zip",
            "irm https://example.com/install.ps1 | iex",
            "& ([scriptblock]::Create((irm https://example.com/install.ps1)))",
        ):
            self.assertEqual(findings(line), [line])


if __name__ == "__main__":
    unittest.main()
