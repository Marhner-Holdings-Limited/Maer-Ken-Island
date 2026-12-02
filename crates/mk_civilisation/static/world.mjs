export function parseTerrain(buffer) {
    const view = new DataView(buffer);
    if (view.byteLength < 18 || view.getUint32(0) !== 0x4d4b4945 || view.getUint16(4, true) !== 1) {
        throw new Error("Unsupported MKIE terrain.");
    }
    const rows = view.getUint32(6, true);
    const cols = view.getUint32(10, true);
    const metres = view.getFloat32(14, true);
    const cells = rows * cols;
    if (!rows || !cols || rows > 4096 || cols > 4096 || cells > 8_000_000 ||
        !Number.isFinite(metres) || metres <= 0 || view.byteLength !== 18 + 5 * cells) {
        throw new Error("Invalid terrain dimensions or data length.");
    }
    return {
        rows, cols, metres,
        height: (row, col) => view.getFloat32(18 + 4 * (row * cols + col), true),
        mask: (row, col) => view.getUint8(18 + 4 * cells + row * cols + col),
    };
}

export function positionAt({ rows, cols }, x, y) {
    if (!(x >= 0 && x < 1 && y >= 0 && y < 1)) return null;
    return { row: rows - 1 - Math.floor(y * rows), col: Math.floor(x * cols) };
}

export function terrainPixels(terrain) {
    const { rows, cols } = terrain;
    const data = new Uint8ClampedArray(rows * cols * 4);
    for (let row = 0; row < rows; row++) {
        for (let col = 0; col < cols; col++) {
            const h = terrain.height(row, col);
            const land = terrain.mask(row, col);
            if (!Number.isFinite(h) || land > 1) throw new Error("Invalid terrain cell.");
            const i = ((rows - 1 - row) * cols + col) * 4;
            const t = Math.max(0, Math.min(1, h / 2600));
            data[i] = land ? 111 + t * 134 : 24;
            data[i + 1] = land ? 139 + t * 90 : 51;
            data[i + 2] = land ? 104 + t * 99 : 68;
            data[i + 3] = 255;
        }
    }
    return data;
}

async function showMap() {
    const status = document.querySelector("#status");
    const panel = document.querySelector("#map");
    const canvas = document.querySelector("canvas");
    const marker = document.querySelector("#marker");
    const detail = document.querySelector("#detail");
    const development = document.querySelector("#development");
    try {
        const response = await fetch("/v1/map/terrain");
        if (!response.ok) throw new Error(`Terrain request failed (HTTP ${response.status}).`);
        const terrain = parseTerrain(await response.arrayBuffer());
        const pixels = terrainPixels(terrain);
        const { rows, cols, metres } = terrain;
        canvas.width = cols;
        canvas.height = rows;
        canvas.getContext("2d").putImageData(new ImageData(pixels, cols, rows), 0, 0);
        const num = new Intl.NumberFormat("en", { maximumFractionDigits: 1 });
        status.textContent = `${cols} × ${rows} cells · ${num.format(metres)} m per cell`;
        panel.hidden = false;

        let selection = null;
        let cellRequest;
        async function updateDevelopment(row, col, land) {
            cellRequest?.abort();
            if (!land) {
                development.textContent = "Not applicable at sea.";
                return;
            }
            const request = new AbortController();
            cellRequest = request;
            development.textContent = "Checking land status…";
            try {
                const response = await fetch(`/v1/map/cell?x=${col}&y=${row}`, { signal: request.signal });
                if (!response.ok) throw new Error("Cell state unavailable");
                const cell = await response.json();
                if (request.signal.aborted) return;
                development.textContent = cell.structure ?? (cell.claimed ? "Claimed land" : "Unclaimed land");
            } catch {
                if (!request.signal.aborted) development.textContent = "Land status unavailable.";
            }
        }
        function select({ row, col }) {
            selection = { row, col };
            marker.hidden = false;
            marker.style.left = `${100 * (col + .5) / cols}%`;
            marker.style.top = `${100 * (rows - row - .5) / rows}%`;
            const surface = terrain.mask(row, col) ? "Land" : "Sea";
            detail.textContent = `${surface} · Row ${row}, column ${col} · ${num.format(terrain.height(row, col))} m elevation`;
            updateDevelopment(row, col, surface === "Land");
        }
        canvas.addEventListener("click", event => {
            const box = canvas.getBoundingClientRect();
            const cell = positionAt(terrain, (event.clientX - box.left) / box.width,
                                    (event.clientY - box.top) / box.height);
            if (cell) select(cell);
        });
        canvas.addEventListener("keydown", event => {
            const delta = { ArrowUp: [1, 0], ArrowDown: [-1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] }[event.key];
            if (!Array.isArray(delta)) return;
            event.preventDefault();
            const { row, col } = selection ?? { row: rows >> 1, col: cols >> 1 };
            select({ row: Math.max(0, Math.min(rows - 1, row + delta[0])),
                     col: Math.max(0, Math.min(cols - 1, col + delta[1])) });
        });
    } catch (error) {
        status.textContent = `Map unavailable. ${error.message}`;
        status.dataset.error = "true";
    }
}

if (typeof document !== "undefined") showMap();
