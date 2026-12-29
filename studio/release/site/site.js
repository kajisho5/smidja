// Use real fragment links so reload, bookmarks and Back work with no router.
function showPanel() {
  const current = ['#update', '#support'].includes(location.hash) ? location.hash : '#start';
  for (const panel of document.querySelectorAll('.panel')) panel.hidden = '#' + panel.id !== current;
  for (const link of document.querySelectorAll('nav a')) {
    if (link.hash === current) link.setAttribute('aria-current', 'location');
    else link.removeAttribute('aria-current');
  }
  if (location.hash) {
    const panel = document.querySelector(current);
    panel.focus({preventScroll: true});
    document.querySelector('.guide').scrollIntoView({block: 'nearest'});
  }
}
window.addEventListener('hashchange', showPanel);
showPanel();
