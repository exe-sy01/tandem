(() => {
  const policy = document.createElement("meta");
  policy.httpEquiv = "Content-Security-Policy";
  policy.content = "default-src 'none'; media-src blob:; style-src 'unsafe-inline'";
  document.head.append(policy);
  document.body.style = "background:#101116;margin:0;overflow:hidden";
  const file = document.createElement("input"), clip = document.createElement("video");
  file.type = "file";
  file.hidden = true;
  clip.style = "width:100vw;height:100vh;object-fit:contain";
  clip.preload = "auto";
  clip.playsInline = true;
  clip.volume = 0.65;
  document.body.append(file,clip);
  const report = () => tandemEvent(JSON.stringify({
    time:clip.currentTime, length:clip.duration, playing:!clip.paused, video:clip.videoWidth>0,
    error:clip.error?.code || 0, ready:clip.readyState>0
  }));
  for (const event of ["loadedmetadata","durationchange","playing","pause","ended","seeked","timeupdate","error"]) {
    clip.addEventListener(event,report);
  }
  window.loadClip = () => { clip.src = URL.createObjectURL(file.files[0]); };
  window.clipControl = c => {
    if ("volume" in c) clip.volume=c.volume;
    if ("loop" in c) clip.loop=c.loop;
    if ("seek" in c) clip.currentTime=c.seek;
    if (c.play===false) clip.pause();
    if (c.play===true) clip.play().catch(e => {
      if(e.name!=="AbortError") tandemEvent(JSON.stringify({error:5}));
    });
  };
})();