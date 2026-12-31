// Only the caller can establish observation identity. A hit never creates a link.
export function bindObservation(node, activate) {
  node.tabIndex = 0;
  node.onclick = event => {
    if (!event.target.closest?.('button,summary,a,input,select,textarea')) activate();
  };
  node.onkeydown = event => {
    if (event.target !== node || event.altKey || event.ctrlKey || event.metaKey ||
        !['Enter', ' '].includes(event.key)) return;
    event.preventDefault();
    activate();
  };
}

export function markObservation(node) {
  const outline = node.style.outline;
  const current = node.getAttribute('aria-current');
  node.setAttribute('aria-current', 'true');
  node.style.outline = '3px double currentColor';
  return () => {
    node.style.outline = outline;
    if (current === null) node.removeAttribute('aria-current');
    else node.setAttribute('aria-current', current);
  };
}

export function nearestObservation(points, x, y, radius) {
  let best = radius * radius, match;
  for (const point of points) {
    const distance = (point.x - x) ** 2 + (point.y - y) ** 2;
    if (distance < best) {
      best = distance;
      match = point;
    } else if (distance === best && match?.key !== point.key) match = undefined;
  }
  return match?.key;
}

// The renderer reads the selection only for the exact supplied view.
const marked = new WeakMap();
export function markPoint(view, index) {
  marked.set(view, index);
  return () => { if (marked.get(view) === index) marked.delete(view); };
}
export function markedPoint(view) {
  return marked.get(view);
}

export function drawObservationRing(ctx, view, index, x, y, radius) {
  if (markedPoint(view) !== index) return;
  ctx.save();
  ctx.lineWidth = 3;
  ctx.setLineDash([4,2]);
  ctx.beginPath();
  ctx.arc(x, y, Math.max(6, radius) + 5, 0, Math.PI * 2);
  ctx.stroke();
  ctx.restore();
}
