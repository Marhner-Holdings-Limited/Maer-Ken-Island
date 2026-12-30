// Shared interactive canvas map engine for God's UI and Public Spectator UI.
// Pure coordinate/marker helpers are exported so Node tests can exercise them
// directly without a browser DOM.
"use strict";

export const CLOSEST_MPP = 0.02;
const TREES_VISIBLE_PX = 60;

const KIND_COLOUR = {
  Tree: "#3f9f54",
  Shrub: "#7fbe4a",
  Grass: "#b9d169",
};

export function metresToScreen(view, width, height, x, y) {
  return [width / 2 + (x - view.cx) / view.mpp, height / 2 - (y - view.cy) / view.mpp];
}

export function screenToMetres(view, width, height, sx, sy) {
  return [view.cx + (sx - width / 2) * view.mpp, view.cy - (sy - height / 2) * view.mpp];
}

export function fitMapMpp(ground, width, height) {
  const w = Math.max(1, width || 1);
  const h = Math.max(1, height || 1);
  return Math.max(ground.widthM / w, ground.heightM / h);
}

export function clampMapView(view, ground, width, height) {
  const fit = fitMapMpp(ground, width, height);
  const mpp = Math.min(Math.max(view.mpp, CLOSEST_MPP), fit);
  const cx = Math.min(Math.max(view.cx, 0), ground.widthM);
  const cy = Math.min(Math.max(view.cy, 0), ground.heightM);
  return { ...view, mpp, cx, cy };
}

export function personWorldPosition(person, cellSizeM) {
  if (!person) return null;
  if (
    Array.isArray(person.position_m) &&
    person.position_m.length === 2 &&
    Number.isFinite(person.position_m[0]) &&
    Number.isFinite(person.position_m[1])
  ) {
    return [person.position_m[0], person.position_m[1]];
  }
  if (
    Array.isArray(person.cell) &&
    person.cell.length === 2 &&
    Number.isSafeInteger(person.cell[0]) &&
    Number.isSafeInteger(person.cell[1]) &&
    person.cell[0] >= 0 &&
    person.cell[1] >= 0 &&
    Number.isFinite(cellSizeM) &&
    cellSizeM > 0
  ) {
    return [(person.cell[1] + 0.5) * cellSizeM, (person.cell[0] + 0.5) * cellSizeM];
  }
  return null;
}

export function personMarkerStyle(person, selectedAgentId = null) {
  const selected = Boolean(selectedAgentId && person.agent_id === selectedAgentId);
  const isExternal = person.cognition_provider === "External";
  if (!person.alive) {
    return {
      fill: "#7c858e",
      stroke: "#1f2428",
      ring: selected ? "#ffffff" : null,
      radius: selected ? 6 : 4,
    };
  }
  if (person.asleep) {
    return {
      fill: isExternal ? "#8bb4f8" : "#d9be6c",
      stroke: isExternal ? "#173c7a" : "#4a3c12",
      ring: selected ? "#ffffff" : null,
      radius: selected ? 6.5 : 4.5,
    };
  }
  return {
    fill: isExternal ? "#4f93ff" : "#ffd34d",
    stroke: isExternal ? "#0c2856" : "#3a2c00",
    ring: selected ? "#ffffff" : null,
    radius: selected ? 7 : 5,
  };
}

export function findNearestPersonAtScreen(
  people,
  ground,
  view,
  width,
  height,
  sx,
  sy,
  hitRadiusPx = 12,
) {
  if (!Array.isArray(people) || !view || !view.ready || !ground?.cellM) return null;
  let best = null;
  let bestDist2 = hitRadiusPx * hitRadiusPx;
  for (const person of people) {
    const pos = personWorldPosition(person, ground.cellM);
    if (!pos) continue;
    const [px, py] = metresToScreen(view, width, height, pos[0], pos[1]);
    const dx = px - sx;
    const dy = py - sy;
    const d2 = dx * dx + dy * dy;
    if (d2 <= bestDist2) {
      bestDist2 = d2;
      best = person;
    }
  }
  return best;
}

// Where to draw each wildfire, and how big: its burnt ground to scale, but
// never too small to see.
export function fireMarks(fires, ground, view, width, height) {
  if (!Array.isArray(fires) || !view?.ready || !ground?.cellM) return [];
  return fires
    .filter((fire) => Array.isArray(fire?.cell) && fire.cell.length === 2)
    .map(({ cell: [row, col], burnt_km2: km2 }) => {
      const [x, y] = metresToScreen(
        view,
        width,
        height,
        (col + 0.5) * ground.cellM,
        (row + 0.5) * ground.cellM,
      );
      const acrossM = Math.sqrt((Math.max(0, km2 || 0) * 1e6) / Math.PI);
      return { x, y, radius: Math.max(6, acrossM / view.mpp) };
    });
}

export function formatMetres(m) {
  return m >= 2000 ? `${(m / 1000).toFixed(1)} km` : `${m.toFixed(0)} m`;
}

export function createWorldMap({
  canvas,
  getJson,
  getImage,
  onScaleChange = () => {},
  onCellClick = () => {},
  onPersonClick = () => {},
  onLayerError = () => {},
}) {
  let view = { cx: 0, cy: 0, mpp: 1, ready: false };
  const ground = { rows: 0, cols: 0, cellM: 0, widthM: 0, heightM: 0 };
  const layers = {
    elevation: { src: "/api/map.png", image: null, ready: false, asked: false },
    vegetation: { src: "/api/vegetation.png", image: null, ready: false, asked: false },
    patch: { src: "/api/patch.png", image: null, ready: false, asked: false },
  };

  let layerShown = "elevation";
  let treesShown = null;
  let treeFetch = null;
  let treeTimer = null;
  let treeAgain = false;
  let mapWorld = null;
  let structures = [];
  let townPoint = null;
  let selectedAgentId = null;
  let followAgentId = null;
  let targetCell = null;

  function pixelRatio() {
    return Math.min(window.devicePixelRatio || 1, 2);
  }

  function applyClamp() {
    view = clampMapView(view, ground, canvas.clientWidth, canvas.clientHeight);
  }

  function viewBox() {
    const [x0, y1] = screenToMetres(view, canvas.clientWidth, canvas.clientHeight, 0, 0);
    const [x1, y0] = screenToMetres(
      view,
      canvas.clientWidth,
      canvas.clientHeight,
      canvas.clientWidth,
      canvas.clientHeight,
    );
    return { x0, y0, x1, y1 };
  }

  function wantTrees() {
    if (!view.ready) return;
    if (treeTimer) clearTimeout(treeTimer);
    treeTimer = setTimeout(() => {
      treeTimer = null;
      void fetchTrees();
    }, 180);
  }

  async function fetchTrees() {
    if (treeFetch) {
      treeAgain = true;
      return;
    }
    const box = viewBox();
    const across = (2 * (treesShown ? treesShown.individual_radius_m : 1000)) / view.mpp;
    const cap = across < TREES_VISIBLE_PX ? 200 : 4000;
    treeFetch = (async () => {
      try {
        const data = await getJson(
          `/api/trees?x0=${box.x0.toFixed(1)}&y0=${box.y0.toFixed(1)}` +
            `&x1=${box.x1.toFixed(1)}&y1=${box.y1.toFixed(1)}&cap=${cap}`,
        );
        treesShown = data.trees;
        draw();
      } catch (error) {
        if (error?.name !== "AbortError" && error?.status !== 404) {
          onLayerError(error);
        }
      } finally {
        treeFetch = null;
        if (treeAgain) {
          treeAgain = false;
          wantTrees();
        }
      }
    })();
  }

  async function loadLayer(key) {
    const layer = layers[key];
    if (!layer || layer.asked) return;
    layer.asked = true;
    try {
      const url = await getImage(layer.src);
      const image = new Image();
      image.addEventListener("load", () => {
        layer.ready = true;
        URL.revokeObjectURL(url);
        draw();
      });
      image.addEventListener("error", () => URL.revokeObjectURL(url));
      image.src = url;
      layer.image = image;
    } catch (error) {
      layer.asked = false;
      onLayerError(error);
    }
  }

  function draw() {
    if (!canvas || !view.ready) return;
    const ratio = pixelRatio();
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    if (!w || !h) return;
    if (canvas.width !== Math.round(w * ratio) || canvas.height !== Math.round(h * ratio)) {
      canvas.width = Math.round(w * ratio);
      canvas.height = Math.round(h * ratio);
    }
    const ctx = canvas.getContext("2d");
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, w, h);
    ctx.fillStyle = "#0b1016";
    ctx.fillRect(0, 0, w, h);

    const islandLayer = layers[layerShown];
    if (islandLayer && islandLayer.ready) {
      const [sx0, sy0] = metresToScreen(view, w, h, 0, ground.heightM);
      const [sx1, sy1] = metresToScreen(view, w, h, ground.widthM, 0);
      ctx.imageSmoothingEnabled = ground.cellM / view.mpp < 1;
      ctx.drawImage(islandLayer.image, sx0, sy0, sx1 - sx0, sy1 - sy0);
    }

    if (layerShown === "vegetation" && layers.patch.ready && treesShown && treesShown.patch) {
      const [px, py, pw, ph] = treesShown.patch;
      const [sx0, sy0] = metresToScreen(view, w, h, px, py + ph);
      const [sx1, sy1] = metresToScreen(view, w, h, px + pw, py);
      ctx.imageSmoothingEnabled = pw / layers.patch.image.naturalWidth / view.mpp < 1;
      ctx.drawImage(layers.patch.image, sx0, sy0, sx1 - sx0, sy1 - sy0);
    }

    if (treesShown) {
      if (treesShown.yard) {
        const [yw, yso, ye, yno] = treesShown.yard;
        const [yx0, yy0] = metresToScreen(view, w, h, yw, yno);
        const [yx1, yy1] = metresToScreen(view, w, h, ye, yso);
        if (yx1 - yx0 > 3) {
          ctx.strokeStyle = "rgba(255, 255, 255, 0.5)";
          ctx.lineWidth = 1;
          ctx.setLineDash([3, 3]);
          ctx.strokeRect(yx0, yy0, yx1 - yx0, yy1 - yy0);
          ctx.setLineDash([]);
        }
      }
      const [cxs, cys] = metresToScreen(
        view,
        w,
        h,
        treesShown.individual_centre_m[0],
        treesShown.individual_centre_m[1],
      );
      ctx.strokeStyle = "rgba(90, 220, 130, 0.55)";
      ctx.lineWidth = 1.5;
      ctx.setLineDash([5, 4]);
      ctx.beginPath();
      ctx.arc(cxs, cys, treesShown.individual_radius_m / view.mpp, 0, Math.PI * 2);
      ctx.stroke();
      ctx.setLineDash([]);

      for (const tree of treesShown.trees) {
        const [sx, sy] = metresToScreen(view, w, h, tree.x_m, tree.y_m);
        if (sx < -8 || sy < -8 || sx > w + 8 || sy > h + 8) continue;
        ctx.fillStyle = KIND_COLOUR[tree.kind] || "#6aa84f";
        ctx.beginPath();
        ctx.arc(sx, sy, Math.max(1.3, tree.stem_diameter_m / 2 / view.mpp), 0, Math.PI * 2);
        ctx.fill();
      }
    }

    if (mapWorld?.estate?.cell) {
      const [r, c] = mapWorld.estate.cell;
      const [sx, sy] = metresToScreen(view, w, h, (c + 0.5) * ground.cellM, (r + 0.5) * ground.cellM);
      const side = Math.max(12, ground.cellM / view.mpp);
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 2;
      ctx.strokeRect(sx - side / 2, sy - side / 2, side, side);
    }

    if (townPoint) {
      const [tx, ty] = metresToScreen(view, w, h, townPoint[0], townPoint[1]);
      ctx.fillStyle = "#25bdb3";
      ctx.strokeStyle = "#063b42";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(tx, ty - 9);
      ctx.lineTo(tx + 9, ty);
      ctx.lineTo(tx, ty + 9);
      ctx.lineTo(tx - 9, ty);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();
    }

    for (const s of structures) {
      if (!Array.isArray(s.cell)) continue;
      const [r, c] = s.cell;
      const [sx, sy] = metresToScreen(view, w, h, (c + 0.5) * ground.cellM, (r + 0.5) * ground.cellM);
      ctx.fillStyle = "#e8663c";
      ctx.strokeStyle = "#4a1a08";
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.arc(sx, sy, 5, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }

    for (const { x, y, radius } of fireMarks(mapWorld?.fires, ground, view, w, h)) {
      ctx.fillStyle = "rgba(255, 90, 20, 0.55)";
      ctx.strokeStyle = "#ffe08a";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(x, y, radius, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }

    if (targetCell) {
      const [tx, ty] = metresToScreen(
        view,
        w,
        h,
        (targetCell.col + 0.5) * ground.cellM,
        (targetCell.row + 0.5) * ground.cellM,
      );
      ctx.strokeStyle = "#ff5b4d";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(tx, ty, 11, 0, Math.PI * 2);
      ctx.moveTo(tx - 15, ty);
      ctx.lineTo(tx - 6, ty);
      ctx.moveTo(tx + 6, ty);
      ctx.lineTo(tx + 15, ty);
      ctx.moveTo(tx, ty - 15);
      ctx.lineTo(tx, ty - 6);
      ctx.moveTo(tx, ty + 6);
      ctx.lineTo(tx, ty + 15);
      ctx.stroke();
    }

    if (mapWorld?.people) {
      const showLabels = view.mpp <= 120;
      for (const person of mapWorld.people) {
        const pos = personWorldPosition(person, ground.cellM);
        if (!pos) continue;
        const [sx, sy] = metresToScreen(view, w, h, pos[0], pos[1]);
        if (sx < -24 || sy < -24 || sx > w + 24 || sy > h + 24) continue;
        const style = personMarkerStyle(person, selectedAgentId);
        if (style.ring) {
          ctx.strokeStyle = style.ring;
          ctx.lineWidth = 2;
          ctx.beginPath();
          ctx.arc(sx, sy, style.radius + 4, 0, Math.PI * 2);
          ctx.stroke();
        }
        ctx.fillStyle = style.fill;
        ctx.strokeStyle = style.stroke;
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.arc(sx, sy, style.radius, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();

        if (showLabels || person.agent_id === selectedAgentId) {
          ctx.font = "600 11px system-ui, sans-serif";
          ctx.textBaseline = "bottom";
          ctx.fillStyle = "rgba(11, 16, 22, 0.78)";
          const label = person.agent_id;
          const tw = ctx.measureText(label).width;
          ctx.fillRect(sx + 8, sy - 16, tw + 8, 16);
          ctx.fillStyle = "#f4f7f5";
          ctx.fillText(label, sx + 12, sy - 3);
        }
      }
    }

    onScaleChange({
      acrossMetres: w * view.mpp,
      acrossLabel: `${formatMetres(w * view.mpp)} across`,
      mpp: view.mpp,
      layerShown,
      treesShown,
      ground: { ...ground },
    });
  }

  function goTo(x, y, mpp) {
    view = { ...view, cx: x, cy: y, mpp: mpp ?? view.mpp };
    applyClamp();
    draw();
    wantTrees();
  }

  function zoomAt(factor, sx, sy) {
    if (!view.ready) return;
    const [bx, by] = screenToMetres(view, canvas.clientWidth, canvas.clientHeight, sx, sy);
    view.mpp *= factor;
    applyClamp();
    const [ax, ay] = screenToMetres(view, canvas.clientWidth, canvas.clientHeight, sx, sy);
    view.cx += bx - ax;
    view.cy += by - ay;
    applyClamp();
    draw();
    wantTrees();
  }

  function wire() {
    canvas.addEventListener(
      "wheel",
      (event) => {
        if (!view.ready) return;
        event.preventDefault();
        const box = canvas.getBoundingClientRect();
        zoomAt(
          Math.exp(event.deltaY * 0.0015),
          event.clientX - box.left,
          event.clientY - box.top,
        );
      },
      { passive: false },
    );

    let dragging = null;
    canvas.addEventListener("pointerdown", (event) => {
      if (!view.ready) return;
      canvas.setPointerCapture(event.pointerId);
      dragging = { x: event.clientX, y: event.clientY, moved: 0 };
      canvas.classList.add("map-dragging");
    });
    canvas.addEventListener("pointermove", (event) => {
      if (!dragging) return;
      const dx = event.clientX - dragging.x;
      const dy = event.clientY - dragging.y;
      dragging.moved += Math.abs(dx) + Math.abs(dy);
      dragging.x = event.clientX;
      dragging.y = event.clientY;
      view.cx -= dx * view.mpp;
      view.cy += dy * view.mpp;
      applyClamp();
      draw();
    });
    canvas.addEventListener("pointerup", (event) => {
      if (!dragging) return;
      const moved = dragging.moved;
      dragging = null;
      canvas.classList.remove("map-dragging");
      if (moved > 4) {
        wantTrees();
        return;
      }
      const box = canvas.getBoundingClientRect();
      const sx = event.clientX - box.left;
      const sy = event.clientY - box.top;
      const hitPerson = findNearestPersonAtScreen(
        mapWorld?.people,
        ground,
        view,
        canvas.clientWidth,
        canvas.clientHeight,
        sx,
        sy,
      );
      if (hitPerson) {
        onPersonClick(hitPerson);
        return;
      }
      const [mx, my] = screenToMetres(view, canvas.clientWidth, canvas.clientHeight, sx, sy);
      const col = Math.floor(mx / ground.cellM);
      const row = Math.floor(my / ground.cellM);
      if (col >= 0 && row >= 0 && col < ground.cols && row < ground.rows) {
        targetCell = { row, col };
        draw();
        onCellClick({ row, col, x_m: mx, y_m: my });
      }
    });
    canvas.addEventListener("pointercancel", () => {
      dragging = null;
      canvas.classList.remove("map-dragging");
    });

    window.addEventListener("resize", () => {
      if (!view.ready) return;
      applyClamp();
      draw();
    });
  }

  wire();

  return {
    updateWorld(world) {
      if (!world || world.running !== true) return;
      mapWorld = world;
      if (!view.ready && world.land) {
        ground.rows = world.land.rows;
        ground.cols = world.land.cols;
        ground.cellM = world.land.cell_size_m;
        ground.widthM = ground.cols * ground.cellM;
        ground.heightM = ground.rows * ground.cellM;
        view.cx = ground.widthM / 2;
        view.cy = ground.heightM / 2;
        view.mpp = fitMapMpp(ground, canvas.clientWidth, canvas.clientHeight);
        view.ready = true;
        void loadLayer("elevation");
        void loadLayer("vegetation");
        void loadLayer("patch");
        wantTrees();
      }
      if (followAgentId) {
        const target = world.people.find((p) => p.agent_id === followAgentId);
        const pos = personWorldPosition(target, ground.cellM);
        if (pos) {
          view.cx = pos[0];
          view.cy = pos[1];
          applyClamp();
        }
      }
      draw();
    },
    setLayer(nextLayer) {
      layerShown = nextLayer === "vegetation" ? "vegetation" : "elevation";
      draw();
    },
    setStructures(nextStructures) {
      structures = Array.isArray(nextStructures) ? nextStructures : [];
      if (view.ready) draw();
    },
    setTownCell(cell) {
      if (
        Array.isArray(cell) &&
        cell.length === 2 &&
        Number.isSafeInteger(cell[0]) &&
        Number.isSafeInteger(cell[1]) &&
        ground.cellM > 0
      ) {
        townPoint = [(cell[1] + 0.5) * ground.cellM, (cell[0] + 0.5) * ground.cellM];
      } else {
        townPoint = null;
      }
      if (view.ready) draw();
    },
    setSelectedPerson(agentId) {
      selectedAgentId = agentId || null;
      if (view.ready) draw();
    },
    setFollowPerson(agentId) {
      followAgentId = agentId || null;
      if (followAgentId && mapWorld?.people) {
        const target = mapWorld.people.find((p) => p.agent_id === followAgentId);
        const pos = personWorldPosition(target, ground.cellM);
        if (pos && view.ready) {
          view.cx = pos[0];
          view.cy = pos[1];
          applyClamp();
          draw();
          wantTrees();
        }
      }
    },
    focusPerson(agentId, zoomMpp = 40) {
      if (!view.ready || !mapWorld?.people) return false;
      const target = mapWorld.people.find((p) => p.agent_id === agentId);
      const pos = personWorldPosition(target, ground.cellM);
      if (!pos) return false;
      const mpp = target.position_m
        ? zoomMpp / (canvas.clientWidth || 1)
        : (4 * ground.cellM) / (canvas.clientWidth || 1);
      goTo(pos[0], pos[1], mpp);
      return true;
    },
    zoomIn() {
      zoomAt(0.5, canvas.clientWidth / 2, canvas.clientHeight / 2);
    },
    zoomOut() {
      zoomAt(2, canvas.clientWidth / 2, canvas.clientHeight / 2);
    },
    fitWhole() {
      if (!view.ready) return;
      goTo(ground.widthM / 2, ground.heightM / 2, fitMapMpp(ground, canvas.clientWidth, canvas.clientHeight));
    },
    focusEstate() {
      if (!view.ready || !mapWorld?.estate?.cell) return;
      const [r, c] = mapWorld.estate.cell;
      goTo((c + 0.5) * ground.cellM, (r + 0.5) * ground.cellM, 4000 / (canvas.clientWidth || 1));
    },
    focusTown() {
      if (!view.ready || !townPoint) return;
      goTo(townPoint[0], townPoint[1], (8 * ground.cellM) / (canvas.clientWidth || 1));
    },
    focusTrees() {
      if (!view.ready || !treesShown || !treesShown.trees.length) return;
      const [cx, cy] = treesShown.individual_centre_m;
      let best = treesShown.trees[0];
      let near = Infinity;
      for (const t of treesShown.trees) {
        const d = (t.x_m - cx) ** 2 + (t.y_m - cy) ** 2;
        if (d < near) {
          near = d;
          best = t;
        }
      }
      goTo(best.x_m, best.y_m, 40 / (canvas.clientWidth || 1));
    },
    setTargetCell(row, col) {
      targetCell =
        Number.isSafeInteger(row) && Number.isSafeInteger(col) ? { row, col } : null;
      if (view.ready) draw();
    },
    getGround() {
      return { ...ground };
    },
    getTownPoint() {
      return townPoint ? [...townPoint] : null;
    },
  };
}
