# PMOD Forms

[Open the coordinator form](https://almanalaysay93-gif.github.io/pmod-forms/)

Unlock the blank DDRF with the coordinator password. Choose a photo, compare each highlighted value with the source, and enter handwriting manually. Check all three pages before you export. Save the PDF locally or choose an approved Google Drive destination from the system share menu.

The browser uses local character matching and PDF generation. It reads clear printed labels such as AGE and HGB. Verify all values. No cloud OCR or AI service is used. This public static site has no individual accounts or central revocation. The shared password decrypts the form package. Use only approved devices. Sign out to clear the draft.

## Maintenance

The static site uses the bundled pdf-lib 1.17.1 under the MIT license in LICENSE.md. Python generates the reference templates and encrypted bundle offline. Run build.py with the directory containing the blank template.pdf and p0.png through p2.png. Keep the generated access file outside the repository. Never commit records or passwords.

The synthetic test in verify.py uses Chrome, Playwright, Pillow and PyMuPDF. The builder requires NumPy, OpenCV, Pillow and cryptography.
