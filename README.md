# PMOD Forms

[Open the coordinator form](https://almanalaysay93-gif.github.io/pmod-forms/)

Sign in and choose one of 11 forms. Save before you switch forms. Switching clears the current draft.

For DDRF, type in the highlighted spaces on the original page or select Guided fields. Choose a photo, compare each highlighted value with the source, and enter handwriting manually. Check all three pages before you export. Save the PDF locally or choose an approved Google Drive destination from the system share menu.

For the other ten forms, tap the page and type directly. Tap existing text to edit it. Press Enter to finish or Escape to cancel. You can also select a scanned line and tap the page to edit it there. Zoom in for small boxes. Use Check, Signature, Erase and Undo as needed. Each signature must be placed on the page before export. Review every page.

The browser uses local character matching and PDF generation. It reads clear printed labels such as AGE and HGB. Verify all values. No cloud OCR or AI service is used. This public static site has no individual accounts or central revocation. The shared password decrypts the form package. Use only approved devices. Sign out to clear the draft.

## Maintenance

The browser app is Rust compiled to WebAssembly. Build it from the repository root with `cargo build --release --target wasm32-unknown-unknown --lib`, then `wasm-bindgen --target web --out-dir pkg target/wasm32-unknown-unknown/release/pmod_forms.wasm`, using the wasm-bindgen CLI at the same version as the crate (0.2.130). Commit the `pkg` folder with the site. Run `python tests/fixtures/make_fixtures.py` once, then `cargo test` for the native tests. The fixtures use a test password and are not committed. Python generates the reference templates and encrypted bundle offline. Run build.py with two arguments. The first directory contains the blank template.pdf and p0.png through p2.png. The second contains the eleven original blank PDFs. Install PyMuPDF 1.28.2 for vector clipping and page previews. The build moves Clinical Profile to page 2 and the complete Hematology and ABG tables to page 3. It joins the TOD-F10 date row to the sign-off table. Review pagination.py before replacing those source revisions. Deploy form.bin and the forms directory together. Keep the generated access file outside the repository. Never commit records or passwords.

The synthetic test in verify.py uses Chrome, Playwright, Pillow and PyMuPDF. The builder requires NumPy, OpenCV, Pillow and cryptography.
