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
const toggle = document.querySelector('#toggle-handler');
const result = document.querySelector('.code-result samp');
const saved = result.textContent;
const flavorControls = document.querySelectorAll('.flavor-controls button[data-flavor]');

function selectFlavor(button) {
  const flavor = button.dataset.flavor;
  result.textContent = result.classList.contains('rejected')
    ? `Nothing handles \`Database.${flavor === 'python' ? 'add_user' : 'addUser'}\` at program entry.` : saved;
  for (const control of flavorControls) {
    control.setAttribute('aria-pressed', String(control === button));
  }
  for (const source of document.querySelectorAll('[data-source-flavor]')) {
    source.inert = source.dataset.sourceFlavor !== flavor || source.hasAttribute('data-unhandled') !== result.classList.contains('rejected');
  }
  document.querySelector('#source-extension').textContent = { default: '.osp', ml: '.ospml', python: '.py' }[flavor];
}

toggle.hidden = false;
toggle.addEventListener('click', () => {
  const rejected = result.classList.toggle('rejected');
  toggle.textContent = rejected ? 'Restore database handler' : 'Remove database handler';
  selectFlavor(document.querySelector('.flavor-controls [aria-pressed="true"]'));
});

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
