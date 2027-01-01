const body = document.body;
const rows = Array.from(document.querySelectorAll('li'));
let chosen = 0;

function choose(i) {
  chosen = (i + rows.length) % rows.length;
  rows.forEach((r, n) => r.classList.toggle('on', n === chosen));
}

function tell(act, step) {
  return fetch('https://' + GetParentResourceName() + '/act', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ act: act, step: step || 1 })
  }).then((r) => r.json()).then((answer) => {
    const row = rows.find((r) => r.dataset.act === act);
    if (row && answer && answer.value !== undefined) row.querySelector('.value').textContent = answer.value;
  }).catch(() => {});
}

rows.forEach((row, i) => {
  row.addEventListener('mouseenter', () => choose(i));
  row.addEventListener('click', () => tell(row.dataset.act, 1));
  row.addEventListener('contextmenu', (e) => { e.preventDefault(); tell(row.dataset.act, -1); });
});

window.addEventListener('message', (e) => {
  if (e.data.open !== undefined) body.classList.toggle('hidden', !e.data.open);
});

window.addEventListener('keydown', (e) => {
  if (body.classList.contains('hidden')) return;
  if (e.key === 'ArrowDown') choose(chosen + 1);
  else if (e.key === 'ArrowUp') choose(chosen - 1);
  else if (e.key === 'ArrowRight' || e.key === 'Enter') tell(rows[chosen].dataset.act, 1);
  else if (e.key === 'ArrowLeft') tell(rows[chosen].dataset.act, -1);
  else if (e.key === 'Escape' || e.key === 'Backspace') tell('resume');
});
