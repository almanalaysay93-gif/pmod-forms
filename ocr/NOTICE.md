# Text reader files

The photo reader uses Tesseract.js 7.0.0 and the Tesseract LSTM core that it loads.

- `tesseract.min.js` and `worker.min.js`: Tesseract.js 7.0.0, Apache License 2.0. See `LICENSE-tesseract.js.md`.
- `core/`: Tesseract core builds from `tesseract.js-core` 7.0.0, Apache License 2.0. See `LICENSE-tesseract-core.txt`.
- `lang/eng.traineddata.gz`: English trained data, `@tesseract.js-data/eng` 1.0.0 (`4.0.0_best_int`), Apache License 2.0.

The reader runs in the browser. Photos are not uploaded.
