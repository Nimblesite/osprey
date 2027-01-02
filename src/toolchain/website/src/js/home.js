// Every film on the page is pre-rendered: each loads and plays only while it is on screen.
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const films = document.querySelectorAll('#flight-video, .loop-film');
const visible = new WeakSet();

async function syncMotion(video) {
  if (reduced.matches || navigator.connection?.saveData || !visible.has(video) || document.hidden) return video.pause();
  video.muted = true;
  if (!video.getAttribute('src')) video.src = video.dataset.src;
  try {
    await video.play();
  } catch (error) {
    if (error.name === 'AbortError') return;
    video.pause();
  }
}

const syncAll = () => films.forEach((video) => void syncMotion(video));
reduced.addEventListener('change', syncAll);
navigator.connection?.addEventListener('change', syncAll);
document.addEventListener('visibilitychange', syncAll);
const onScreen = new IntersectionObserver((entries) => {
  for (const { target, isIntersecting } of entries) {
    if (isIntersecting) visible.add(target);
    else visible.delete(target);
    void syncMotion(target);
  }
}, { threshold: 0.1 });
for (const video of films) onScreen.observe(video);
const flavorControls = document.querySelectorAll('.flavor-controls button[data-flavor]');

function selectFlavor(button) {
  const flavor = button.dataset.flavor;
  for (const control of flavorControls) {
    control.setAttribute('aria-pressed', String(control === button));
  }
  for (const source of document.querySelectorAll('[data-source-flavor]')) {
    source.inert = source.dataset.sourceFlavor !== flavor;
  }
  document.querySelector('#source-extension').textContent = { default: '.osp', ml: '.ospml', python: '.py' }[flavor];
}

for (const button of flavorControls) {
  button.addEventListener('click', () => selectFlavor(button));
}

const sections = document.querySelectorAll('.home .native-copy, .home .pillars-grid article');
const reveal = new IntersectionObserver((entries) => {
  for (const entry of entries) {
    if (!entry.isIntersecting) continue;
    entry.target.classList.add('is-revealed');
    reveal.unobserve(entry.target);
  }
}, { threshold: 0.08 });
for (const section of sections) reveal.observe(section);
document.querySelector('.home').classList.add('motion-ready');
