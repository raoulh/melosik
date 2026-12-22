"""PNG views of the model: a z-buffer in numpy, build123d brings no renderer."""

import numpy as np
from PIL import Image

BACKGROUND = (250, 250, 248)
LIGHT = np.array([-0.35, -0.6, 0.72])


def mesh(shape, tolerance=0.15, angle=0.35):
    vertices, triangles = shape.tessellate(tolerance, angle)
    return np.array([(v.X, v.Y, v.Z) for v in vertices]), np.array(triangles, dtype=int)


def camera(azimuth, elevation):
    """Right, up and view axes. Azimuth 0 looks at the front panel, 180 at the back."""
    a, e = np.radians(azimuth), np.radians(elevation)
    view = np.array([np.sin(a) * np.cos(e), np.cos(a) * np.cos(e), -np.sin(e)])
    right = np.array([np.cos(a), -np.sin(a), 0.0])
    return right, np.cross(right, view), view


def _edges(depth, ids):
    """Dark line where the depth or the part changes."""
    out = np.zeros(depth.shape, bool)
    for axis in (0, 1):
        a, b = np.moveaxis(depth, axis, 0), np.moveaxis(ids, axis, 0)
        jump = np.abs(a[2:] - 2 * a[1:-1] + a[:-2]) > 0.9
        change = b[1:-1] != b[:-2]
        np.moveaxis(out, axis, 0)[1:-1] |= np.nan_to_num(jump | change, nan=1).astype(bool)
    return out


def render(parts, path, azimuth=30, elevation=25, size=1000):
    """parts: list of (vertices, triangles, rgb)."""
    right, up, view = camera(azimuth, elevation)
    basis = np.stack([right, up, view], axis=1)
    light = LIGHT @ np.array([right, -view, up])
    light = light / np.linalg.norm(light)
    projected = [(v @ basis, v, t, c) for v, t, c in parts]
    low = np.min([p.min(0) for p, *_ in projected], 0)[:2]
    high = np.max([p.max(0) for p, *_ in projected], 0)[:2]
    scale = (size - 40) / max(high - low)
    w, h = (int(x) for x in np.ceil((high - low) * scale) + 40)
    depth = np.full((h, w), np.inf)
    ids = np.full((h, w), -1)
    image = np.full((h, w, 3), BACKGROUND, float)
    for number, (p, world, triangles, colour) in enumerate(projected):
        xy = np.column_stack([(p[:, 0] - low[0]) * scale + 20, (high[1] - p[:, 1]) * scale + 20])
        a, b, c = (world[triangles[:, i]] for i in range(3))
        normals = np.cross(b - a, c - a)
        length = np.linalg.norm(normals, axis=1)
        shade = 0.45 + 0.55 * np.abs(normals @ light) / np.where(length == 0, 1, length)
        for k, tri in enumerate(triangles):
            q = xy[tri]
            x0, y0 = np.maximum(np.floor(q.min(0)).astype(int), 0)
            x1, y1 = np.minimum(np.ceil(q.max(0)).astype(int) + 1, (w, h))
            det = (q[1, 0] - q[0, 0]) * (q[2, 1] - q[0, 1]) - (q[2, 0] - q[0, 0]) * (q[1, 1] - q[0, 1])
            if x1 <= x0 or y1 <= y0 or abs(det) < 1e-9:
                continue
            gx, gy = np.meshgrid(np.arange(x0, x1), np.arange(y0, y1))
            s = ((gx - q[0, 0]) * (q[2, 1] - q[0, 1]) - (gy - q[0, 1]) * (q[2, 0] - q[0, 0])) / det
            t = ((gy - q[0, 1]) * (q[1, 0] - q[0, 0]) - (gx - q[0, 0]) * (q[1, 1] - q[0, 1])) / det
            z = p[tri[0], 2] + s * (p[tri[1], 2] - p[tri[0], 2]) + t * (p[tri[2], 2] - p[tri[0], 2])
            inside = (s >= -1e-6) & (t >= -1e-6) & (s + t <= 1 + 1e-6)
            window = (slice(y0, y1), slice(x0, x1))
            nearer = inside & (z < depth[window])
            depth[window][nearer] = z[nearer]
            ids[window][nearer] = number
            image[window][nearer] = np.array(colour) * shade[k]
    image[_edges(np.where(np.isinf(depth), 1e4, depth), ids)] *= 0.35
    Image.fromarray(image.clip(0, 255).astype("uint8")).save(path)
