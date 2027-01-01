// Evaluated only in the launcher's blank tab. Retry on a fresh document
// if Chromium is still registering content scripts on the first attempt.
new Promise((resolve) => {
  if (location.href !== "about:blank") return resolve(false);
  const origin = "http://LOOPBACK_ADDRESS";
  const frame = document.createElement("iframe");
  frame.hidden = true;
  const finish = (ok) => {
    clearTimeout(deadline);
    window.removeEventListener("message", onResult);
    frame.remove();
    resolve(ok);
  };
  const onResult = (event) => {
    if (event.origin !== origin || event.source !== frame.contentWindow) return;
    if (event.data === true) finish(true);
    else
      setTimeout(() => {
        if (frame.isConnected) frame.src = origin;
      }, 150);
  };
  const deadline = setTimeout(() => finish(false), 4500);
  window.addEventListener("message", onResult);
  frame.src = origin;
  document.documentElement.appendChild(frame);
});
