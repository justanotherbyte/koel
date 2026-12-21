import * as T from "three";

const canvas = document.querySelector(".hero-art");
const scene = new T.Scene();
const camera = new T.OrthographicCamera(0, 456, 348, 0, 1, 1000);
camera.position.z = 500;
const rust = new T.Group(),
  chip = new T.Group(),
  tick = new T.Group();
scene.add(rust, chip, tick);
rust.position.set(125, 240, -80);
chip.position.set(238, 120, 50);
tick.position.set(376, 234, -40);

// Broad studio strips in view space. Both interfaces of the glass contribute,
// so the back bevel and the pins remain visible through the cloudy front.
function glass(tint, edge, density, metal = false) {
  return new T.ShaderMaterial({
    uniforms: {
      tint: { value: new T.Vector3(...tint) },
      edge: { value: new T.Vector3(...edge) },
      density: { value: density },
      metal: { value: metal },
    },
    transparent: !metal,
    depthWrite: metal,
    side: T.DoubleSide,
    vertexShader: `
      varying vec3 n, p; varying float face;
      varying vec2 surface;
      void main(){
        surface = position.xy;
        face = abs(normal.z); n = normalMatrix * normal;
        p = (modelViewMatrix * vec4(position,1.)).xyz;
        gl_Position = projectionMatrix * vec4(p,1.);
      }`,
    fragmentShader: `
      varying vec3 n, p; varying float face;
      varying vec2 surface;
      uniform vec3 tint, edge;
      uniform float density;
      uniform bool metal;
      float strip(float d, float width){ return exp(-d*d/(width*width)); }
      void main(){
        vec3 N = normalize(n) * (gl_FrontFacing ? 1. : -1.);
        vec3 eye = normalize(vec3((p.xy-vec2(228.,174.))*.0016, -1.));
        vec3 r = reflect(eye,N);
        float rim = pow(1.-abs(N.z),1.3);
        float key = strip(r.x+.64+r.y*.35,.19) + .75*strip(r.y-.83,.16)
                  + .65*strip(r.x-.92,.12) + .55*strip(r.y+.92,.12);
        float light = max(dot(N, normalize(vec3(-.5,.8,1.))),0.);
        float grain = fract(sin(dot(gl_FragCoord.xy,vec2(12.9898,78.233)))*43758.5453)-.5;
        vec3 color = tint*(.74+.32*light) + grain*.015;
        if(metal){
          gl_FragColor = vec4(color*(.45+key*.78+.26*light)+.06*rim,1.);
          return;
        }
        // Feathered studio reflections slide across the front as the glass tilts.
        if(gl_FrontFacing){
          vec2 uv = surface / 80. + .8 * (N.xy - vec2(-.27,.35));
          float across = dot(uv,vec2(.82,-.57));
          float along = dot(uv,vec2(.57,.82));
          float softbox = strip(across+.56,.46) * strip(along-.12,.95);
          float bounce = strip(across-.79,.30) * strip(along+.26,.72);
          color += face * (vec3(.095,.10,.115)*softbox + edge*.11*bounce);
        }
        float bevel = 4.*face*(1.-face);
        color += edge*(.09*rim + .30*bevel + key*(.018+.68*rim));
        color += vec3(.18,.165,.15)*(key+.23)*(bevel+.46*rim);
        float alpha = mix(density,.95,max(rim,bevel));
        if(!gl_FrontFacing) alpha *= .66;
        gl_FragColor = vec4(color,alpha);
      }`,
  });
}
const neutral = glass([0.205, 0.19, 0.21], [0.66, 0.6, 0.55], 0.52);
const lavender = glass([0.18, 0.15, 0.22], [0.44, 0.34, 0.51], 0.69);
const die = glass([0.24, 0.19, 0.29], [0.56, 0.46, 0.62], 0.7);
const red = glass([0.17, 0.15, 0.18], [1.55, 0.37, 0.16], 0.48);
const silver = glass([0.4, 0.38, 0.37], [1, 1, 1], 1, true);

function solid(parent, shape, depth, bevel, material, z = 0) {
  const geo = new T.ExtrudeGeometry(shape, {
    depth: depth - 2 * bevel,
    bevelThickness: bevel,
    bevelSize: bevel,
    bevelSegments: 8,
    curveSegments: shape.holes.length ? 48 : 10,
  });
  geo.translate(0, 0, bevel - depth / 2);
  const mesh = new T.Mesh(geo, material);
  mesh.position.z = z;
  parent.add(mesh);
  return mesh;
}

// Round each corner of the outline before polishing its front and back edges.
function outline(points, radius) {
  const shape = new T.Shape();
  const vertices = points.map(([x, y]) => new T.Vector2(x, y));
  vertices.forEach((v, i) => {
    const toward = (offset) => {
      const w = vertices[(i + offset + vertices.length) % vertices.length];
      return v.clone().lerp(w, Math.min(0.46, radius / v.distanceTo(w)));
    };
    const a = toward(-1),
      b = toward(1);
    if (i) shape.lineTo(a.x, a.y);
    else shape.moveTo(a.x, a.y);
    shape.quadraticCurveTo(v.x, v.y, b.x, b.y);
  });
  shape.closePath();
  return shape;
}

const teeth = [];
for (let i = 0; i < 16; i++) {
  for (const [offset, radius] of [
    [-0.117, 76],
    [-0.076, 87],
    [0.076, 87],
    [0.117, 76],
  ]) {
    const angle = (i * Math.PI) / 8 + offset;
    teeth.push([Math.cos(angle) * radius, Math.sin(angle) * radius]);
  }
}
const gear = outline(teeth, 2);
gear.holes.push(new T.Path().absarc(0, 0, 61, 0, 2 * Math.PI, true));
solid(rust, gear, 17, 2.6, neutral);
// Slab-serif R adapted from the Rust logo's vector outline.
const letter = new T.Shape();
letter
  .moveTo(-46, -35)
  .lineTo(-3, -35)
  .lineTo(-3, -24)
  .lineTo(-14, -24)
  .lineTo(-14, -5)
  .lineTo(1, -5)
  .bezierCurveTo(17, -5, 9, -35, 25, -35)
  .lineTo(41, -35)
  .lineTo(47, -26)
  .lineTo(47, -15)
  .lineTo(42, -15)
  .bezierCurveTo(42, -25, 32, -24, 31, -16)
  .quadraticCurveTo(30, -4, 20, 0)
  .bezierCurveTo(43, 5, 39, 35, 16, 35)
  .lineTo(-45, 35)
  .lineTo(-45, 23)
  .lineTo(-31, 23)
  .lineTo(-31, -24)
  .lineTo(-46, -24)
  .closePath();
const counter = new T.Path();
counter
  .moveTo(-14, 24)
  .lineTo(7, 24)
  .bezierCurveTo(23, 24, 23, 5, 7, 5)
  .lineTo(-14, 5)
  .closePath();
letter.holes.push(counter);
solid(rust, letter, 17, 2, neutral);
solid(
  tick,
  outline(
    [
      [-55, -5],
      [-40, 12],
      [-12, -13],
      [35, 44],
      [53, 27],
      [-10, -47],
    ],
    5,
  ),
  16,
  3,
  red,
);

function packageLayer(size, radius, depth, bevel, z, material) {
  const h = size / 2 - bevel;
  solid(
    chip,
    outline(
      [
        [-h, -h],
        [h, -h],
        [h, h],
        [-h, h],
      ],
      radius,
    ),
    depth,
    bevel,
    material,
    z,
  );
}
packageLayer(154, 19, 29, 5, -10, lavender);
packageLayer(151, 18, 13, 5, 8, lavender);
packageLayer(78, 7, 9, 2, 18, lavender);
packageLayer(39, 4, 6, 1.6, 26, die);

// Gull-wing leads, bent down from the package and back out at the foot.
const lead = outline(
  [
    [73, 0],
    [83, 0],
    [89, -10],
    [97, -10],
    [97, -14],
    [86, -14],
    [80, -4],
    [73, -4],
  ],
  1.5,
);
const pin = solid(chip, lead, 7, 0.7, silver);
pin.rotation.x = Math.PI / 2;
pin.removeFromParent();
for (let side = 0; side < 4; side++) {
  const row = new T.Group();
  row.rotation.z = (side * Math.PI) / 2;
  chip.add(row);
  for (let i = 0; i < 6; i++) {
    const copy = pin.clone();
    copy.position.set(0, (i - 2.5) * 16, 4);
    row.add(copy);
  }
}

function pose(x, y) {
  rust.rotation.set(-0.13 + y * 0.18, -0.28 + x * 0.25, 0.04, "ZXY");
  chip.rotation.set(-0.61 + y * 0.16, -0.19 + x * 0.21, -0.25, "ZYX");
  tick.rotation.set(-0.36 + y * 0.22, -0.34 + x * 0.3, -0.08, "ZXY");
}
pose(0, 0);
const context = canvas.getContext("webgl2", { alpha: true, antialias: true });
if (context) start();
else fallback();

function start() {
  const renderer = new T.WebGLRenderer({
    canvas,
    context,
    alpha: true,
    antialias: true,
  });
  const motion = matchMedia("(prefers-reduced-motion: reduce)");
  let x = 0,
    y = 0,
    tx = 0,
    ty = 0,
    frame = 0,
    visible = false,
    tracking = false;
  function schedule() {
    if (visible && !frame) frame = requestAnimationFrame(draw);
  }
  function draw(time) {
    frame = 0;
    if (!visible) return;
    if (motion.matches) {
      x = y = tx = ty = 0;
    } else if (!tracking) {
      // A slow, shallow tilt that eases into the same pose as pointer input.
      tx = 0.22 * Math.sin(time * 0.00074);
      ty = 0.19 * Math.sin(time * 0.00103);
      schedule();
    }
    x += (tx - x) * 0.14;
    y += (ty - y) * 0.14;
    if (Math.abs(x - tx) + Math.abs(y - ty) > 0.001) schedule();
    else {
      x = tx;
      y = ty;
    }
    pose(x, y);
    renderer.render(scene, camera);
  }
  function reset() {
    tracking = false;
    schedule();
  }
  function move(event) {
    if (motion.matches || event.pointerType === "touch") return;
    const box = canvas.getBoundingClientRect();
    const u = (event.clientX - box.left) / box.width,
      v = (event.clientY - box.top) / box.height;
    if (u < 0 || u > 1 || v < 0 || v > 1) return reset();
    tracking = true;
    tx = 2 * u - 1;
    ty = 2 * v - 1;
    schedule();
  }
  const visibility = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    schedule();
  });
  visibility.observe(canvas);
  const resize = new ResizeObserver(() => {
    renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    renderer.setSize(canvas.clientWidth, canvas.clientHeight, false);
    renderer.render(scene, camera);
  });
  resize.observe(canvas);
  canvas.addEventListener("pointerenter", move);
  canvas.addEventListener("pointermove", move);
  canvas.addEventListener("pointerleave", reset);
  canvas.addEventListener("pointercancel", reset);
  canvas.addEventListener("webglcontextrestored", reset);
  motion.addEventListener("change", reset);
  window.addEventListener("pagehide", (event) => {
    if (event.persisted) return;
    cancelAnimationFrame(frame);
    visibility.disconnect();
    resize.disconnect();
    motion.removeEventListener("change", reset);
    scene.traverse((obj) => {
      obj.geometry?.dispose();
      obj.material?.dispose();
    });
    renderer.dispose();
  });
}

// Draw the same outlines once when hardware acceleration is unavailable.
function fallback() {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.translate(0, 348);
  ctx.scale(1, -1);
  scene.updateMatrixWorld();
  for (const group of [rust, tick, chip]) {
    group.traverse((obj) => {
      if (!obj.isMesh) return;
      const shape = obj.geometry.parameters.shapes;
      ctx.beginPath();
      for (const path of [shape, ...shape.holes]) {
        for (const [i, v] of path.getPoints().entries()) {
          const p = new T.Vector3(v.x, v.y, 0).applyMatrix4(obj.matrixWorld);
          if (i) ctx.lineTo(p.x, p.y);
          else ctx.moveTo(p.x, p.y);
        }
        ctx.closePath();
      }
      ctx.lineWidth = obj.material === silver ? 3 : 1;
      ctx.lineJoin = "round";
      ctx.fillStyle =
        obj.material === silver
          ? "#797476"
          : group === chip
            ? "#57496a"
            : "#514c50";
      ctx.strokeStyle = group === tick ? "#bc604b" : "#a395ab";
      ctx.fill("evenodd");
      ctx.stroke();
    });
  }
}
