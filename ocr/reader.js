// Photo text reader. Runs Tesseract.js in a Web Worker on this device.
// The first call downloads the engine and English data. Later calls reuse the worker.
(() => {
  let loading = null;

  function load() {
    if (!loading) {
      loading = Tesseract.createWorker('eng', 1, {
        workerPath: 'ocr/worker.min.js',
        corePath: 'ocr/core/',
        langPath: 'ocr/lang/',
        gzip: true,
        workerBlobURL: false,
        logger: () => {},
      }).catch((error) => {
        loading = null;
        throw error;
      });
    }
    return loading;
  }

  window.pmodReadText = async (canvas) => {
    const worker = await load();
    const { data } = await worker.recognize(canvas);
    return data.text;
  };
})();
