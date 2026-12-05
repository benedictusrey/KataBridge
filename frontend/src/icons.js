const SVG_NS = 'http://www.w3.org/2000/svg';

const ICON_PATHS = {
  search: [
    { tag: 'circle', attrs: { cx: '7', cy: '7', r: '4.5' } },
    { tag: 'path', attrs: { d: 'M10.5 10.5L14 14' } },
  ],
  bookmark: [
    { tag: 'path', attrs: { d: 'M4 2.5h8v11l-4-2.8-4 2.8z' } },
  ],
  bookmarkFilled: [
    { tag: 'path', attrs: { d: 'M4 2.5h8v11l-4-2.8-4 2.8z', fill: 'currentColor' } },
  ],
  copy: [
    { tag: 'rect', attrs: { x: '5.5', y: '5.5', width: '8', height: '8' } },
    { tag: 'path', attrs: { d: 'M3.5 10.5H2.5V2.5h8v1' } },
  ],
  check: [
    { tag: 'path', attrs: { d: 'M3 8.5l3.2 3.2L13 4.5' } },
  ],
  plus: [
    { tag: 'path', attrs: { d: 'M8 3v10M3 8h10' } },
  ],
  settings: [
    { tag: 'path', attrs: { d: 'M2.5 4h11M2.5 8h11M2.5 12h11' } },
    { tag: 'rect', attrs: { x: '4.5', y: '2.5', width: '2', height: '3', fill: 'currentColor' } },
    { tag: 'rect', attrs: { x: '9.5', y: '6.5', width: '2', height: '3', fill: 'currentColor' } },
    { tag: 'rect', attrs: { x: '5.5', y: '10.5', width: '2', height: '3', fill: 'currentColor' } },
  ],
  sun: [
    { tag: 'circle', attrs: { cx: '8', cy: '8', r: '3' } },
    {
      tag: 'path',
      attrs: {
        d: 'M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1.1 1.1M11.5 11.5l1.1 1.1M12.6 3.4l-1.1 1.1M4.5 11.5l-1.1 1.1',
      },
    },
  ],
  moon: [
    { tag: 'path', attrs: { d: 'M12.6 9.8A5 5 0 0 1 6.2 3.4a5.2 5.2 0 1 0 6.4 6.4z' } },
  ],
  database: [
    { tag: 'ellipse', attrs: { cx: '8', cy: '3.8', rx: '5', ry: '1.8' } },
    { tag: 'path', attrs: { d: 'M3 3.8v8.4c0 1 2.2 1.8 5 1.8s5-.8 5-1.8V3.8' } },
    { tag: 'path', attrs: { d: 'M3 8c0 1 2.2 1.8 5 1.8s5-.8 5-1.8' } },
  ],
  compact: [
    { tag: 'path', attrs: { d: 'M2.5 6.5h4v-4M13.5 9.5h-4v4M6.5 6.5L2.5 2.5M9.5 9.5l4 4' } },
  ],
  expand: [
    { tag: 'path', attrs: { d: 'M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10' } },
  ],
  clipboard: [
    { tag: 'rect', attrs: { x: '3.5', y: '3.5', width: '9', height: '10.5' } },
    { tag: 'path', attrs: { d: 'M6 2.5h4v2H6z' } },
  ],
  close: [
    { tag: 'path', attrs: { d: 'M4 4l8 8M12 4l-8 8' } },
  ],
  trash: [
    { tag: 'path', attrs: { d: 'M3 4.5h10M6 4.5V3h4v1.5M4.5 4.5l.6 9h5.8l.6-9' } },
  ],
  edit: [
    { tag: 'path', attrs: { d: 'M11.2 2.8l2 2L5.5 12.5 3 13l.5-2.5z' } },
  ],
  info: [
    { tag: 'circle', attrs: { cx: '8', cy: '8', r: '6' } },
    { tag: 'path', attrs: { d: 'M8 7.5v4' } },
    { tag: 'circle', attrs: { cx: '8', cy: '5', r: '0.6', fill: 'currentColor' } },
  ],
};

/**
 * Create a crisp 16x16 inline SVG icon element without innerHTML.
 * @param {keyof typeof ICON_PATHS} name
 * @returns {SVGSVGElement}
 */
export function createIcon(name) {
  const svg = document.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('width', '16');
  svg.setAttribute('height', '16');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '1.5');
  svg.setAttribute('stroke-linecap', 'square');
  svg.setAttribute('stroke-linejoin', 'miter');
  svg.setAttribute('aria-hidden', 'true');

  const shapes = ICON_PATHS[name] || [];
  for (const shape of shapes) {
    const el = document.createElementNS(SVG_NS, shape.tag);
    for (const [k, v] of Object.entries(shape.attrs)) {
      el.setAttribute(k, v);
    }
    svg.appendChild(el);
  }
  return svg;
}
