const SVG_NS = "http://www.w3.org/2000/svg";

function svg(size, ...circles) {
  const root = document.createElementNS(SVG_NS, "svg");
  root.setAttribute("width", String(size));
  root.setAttribute("height", String(size));
  root.setAttribute("viewBox", "0 0 24 24");
  root.setAttribute("aria-hidden", "true");
  for (const [cx, cy, r] of circles) {
    const circle = document.createElementNS(SVG_NS, "circle");
    circle.setAttribute("cx", String(cx));
    circle.setAttribute("cy", String(cy));
    circle.setAttribute("r", String(r));
    circle.setAttribute("fill", "currentColor");
    root.append(circle);
  }
  return root;
}

export const moreIcon = () => svg(20, [12, 5, 1.8], [12, 12, 1.8], [12, 19, 1.8]);
