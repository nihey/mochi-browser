// Mochi's optional privacy mode. No network or storage access. Keep the seed
// local to this script and partition third-party frames by their top-level site.
(() => {
  "use strict";
  const seed = /*PROFILE_SEED*/ [];
  if (seed.length !== 32) return;
  const ancestors = location.ancestorOrigins;
  const site = ancestors?.length
    ? ancestors[ancestors.length - 1]
    : location.origin;

  // A deterministic mixer for dithering. No page gets a profile ID, and
  // two different top-level origins do not share the same dither pattern.
  function mix(x) {
    x = Math.imul(x ^ (x >>> 16), 0x7feb352d);
    x = Math.imul(x ^ (x >>> 15), 0x846ca68b);
    return x ^ (x >>> 16);
  }
  let pattern = 0;
  for (const byte of seed) pattern = mix(pattern ^ byte);
  for (let i = 0; i < site.length; i++)
    pattern = mix(pattern ^ site.charCodeAt(i));

  // Change at most one low bit of one colour channel per nontransparent
  // pixel. Setting it twice produces the same result. Never edit the source
  // surface, and keep the native origin checks on every read.
  function protect(image, left, top) {
    const { data, width, height } = image;
    if (!(data instanceof Uint8ClampedArray)) return image;
    for (let y = 0; y < height; y++) {
      const row = mix(pattern ^ (top + y));
      for (let x = 0; x < width; x++) {
        const index = (y * width + x) * 4;
        if (!data[index + 3]) continue;
        data[index] = (data[index] & 254) | (mix(row ^ (left + x)) & 1);
      }
    }
    return image;
  }

  const canvas = HTMLCanvasElement.prototype;
  const context = CanvasRenderingContext2D.prototype;
  const nativeRead = context.getImageData;
  for (const proto of [
    context,
    globalThis.OffscreenCanvasRenderingContext2D?.prototype,
  ]) {
    if (!proto) continue;
    const read = proto.getImageData;
    proto.getImageData = function (x, y, w, h, ...options) {
      const image = read.call(this, x, y, w, h, ...options);
      return protect(
        image,
        (x | 0) + Math.min(0, w | 0),
        (y | 0) + Math.min(0, h | 0),
      );
    };
  }

  // Serialize a copy. Native reads reject tainted canvases and the caller
  // still chooses the export format and quality. Avoid doubling the memory
  // footprint of large photos.
  for (const method of ["toDataURL", "toBlob"]) {
    const serialize = canvas[method];
    canvas[method] = function (...args) {
      const { width, height } = this;
      if (!width || !height || width * height > 4194304) {
        return serialize.apply(this, args);
      }
      const copy = document.createElement("canvas");
      copy.width = width;
      copy.height = height;
      const ctx = copy.getContext("2d");
      if (!ctx) return serialize.apply(this, args);
      ctx.drawImage(this, 0, 0);
      const pixels = nativeRead.call(ctx, 0, 0, width, height);
      ctx.putImageData(protect(pixels, 0, 0), 0, 0);
      return serialize.apply(copy, args);
    };
  }

  // Dither offline rendering only. Do not alter microphone input, live
  // playback, silent samples or the sample rate.
  const offline = globalThis.OfflineAudioContext?.prototype;
  if (offline) {
    const render = offline.startRendering;
    const scheduled = new WeakSet();
    offline.startRendering = function (...args) {
      const result = render.apply(this, args);
      if (!scheduled.has(this)) {
        scheduled.add(this);
        this.addEventListener(
          "complete",
          ({ renderedBuffer }) => {
            for (let i = 0; i < renderedBuffer.numberOfChannels; i++) {
              const samples = renderedBuffer.getChannelData(i);
              const channel = mix(pattern ^ i);
              for (let j = 0; j < samples.length; j++) {
                if (samples[j])
                  samples[j] *= 1 + (mix(channel ^ j) / 2147483648) * 0.000001;
              }
            }
          },
          { once: true, capture: true },
        );
      }
      return result;
    };
  }
})();
