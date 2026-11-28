"""
Turns the two Sketchfab models used by the tungsahur mod into the mod's .tsm format.

    blender --background --factory-startup --python import_models.py -- <tung|alien> <scene.gltf> <resources_dir> <preview_dir>

  tung:  "Tung Tung Tung Sahur" by sg6809310 (Nytherix), CC-BY-4.0
         https://sketchfab.com/3d-models/tung-tung-tung-sahur-a45d71f5adc248fca29c3394d0dcf3d7
  alien: "Alien (A-Pose)" by kril, CC-BY-4.0
         https://sketchfab.com/3d-models/alien-a-pose-e5c1eb7795884ca4baff6e937d8749d0

Download each as glTF from Sketchfab and pass its scene.gltf. The script:
  1. joins the model and labels every face with the Minecraft body part it belongs to (head, body, arms, legs, a jaw
     for the voice-chat mouth, Tung's bat), moving Tung's bat into his right hand and dropping the alien's A-pose arms
     to hang like a Minecraft player's;
  2. adds a dark mouth inside (and teeth for the alien) so the jaw can open;
  3. scales it to its in-game height, feet on the ground, facing -Y;
  4. decimates each part to a triangle budget, bakes the original textures (plus soft ambient occlusion) onto one
     1024px texture, and writes <resources_dir>/assets/tungsahur/{models/<name>.tsm, textures/entity/<name>.png}.

Landmarks below are in the source model's own coordinates (Blender Z-up, character facing -Y), read off renders.
Each part's pivot is where it turns: neck for head/body, shoulders, hip joints, the jaw hinge.
"""
import math
import os
import struct
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

argv = sys.argv[sys.argv.index("--") + 1:]
NAME, SRC, RES_DIR, PREVIEW_DIR = argv[:4]
TEX_SIZE = 1024
BUDGET = {"tung": 16000, "alien": 12000}[NAME]
PART_IDS = ["body", "head", "jaw", "arm_r", "arm_l", "leg_r", "leg_l", "bat"]


def select_only(objs):
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]


def flat(name, rgb, rough=0.5):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*rgb, 1)
    b.inputs["Roughness"].default_value = rough
    return m


# ---------------------------------------------------------------- landmarks (source coordinates)

if NAME == "tung":
    HEIGHT = 2.2
    LOG_BOTTOM = -0.27
    LOG_Y = 0.33
    MOUTH_Z = 0.445
    LM = {
        "head": Vector((0, LOG_Y, LOG_BOTTOM)),      # the log turns and nods from its base
        "body": Vector((0, LOG_Y, LOG_BOTTOM)),
        "jaw": Vector((0, 0.30, MOUTH_Z + 0.01)),
        "arm_r": Vector((-0.21, 0.32, 0.28)),
        "arm_l": Vector((0.21, 0.32, 0.28)),
        "leg_r": Vector((-0.09, 0.35, LOG_BOTTOM)),
        "leg_l": Vector((0.09, 0.35, LOG_BOTTOM)),
    }
    LM["bat"] = LM["arm_r"]
else:
    HEIGHT = 1.85
    NECK_Z = 1.44
    MOUTH_Z = 1.505
    SHOULDER = (0.19, 1.34)
    WRIST = (0.52, 0.87)
    ARM_DROP = math.radians(30)
    LM = {
        "head": Vector((0, 0.0, NECK_Z)),
        "body": Vector((0, 0.0, NECK_Z)),
        "jaw": Vector((0, -0.03, MOUTH_Z + 0.005)),
        "arm_r": Vector((-SHOULDER[0], 0, SHOULDER[1])),
        "arm_l": Vector((SHOULDER[0], 0, SHOULDER[1])),
        "leg_r": Vector((-0.09, 0.0, 0.86)),
        "leg_l": Vector((0.09, 0.0, 0.86)),
    }


def seg_dist(p, a, b):
    ab = b - a
    t = max(0.0, min(1.0, (p - a).dot(ab) / ab.length_squared))
    return (p - (a + ab * t)).length


BAT_HANDLE = Vector((0, 0.17, -0.25))
BAT_TIP = Vector((0, -0.50, -0.91))
ARM_TOP = Vector((0.21, 0.32, 0.30))
ARM_BOTTOM = Vector((0.21, 0.31, -0.24))
LOG_HALF = 0.175


def classify_tung(c, island_bat, n=None):
    if island_bat:
        return "bat"
    if c.z < LOG_BOTTOM:
        return "leg_r" if c.x < 0 else "leg_l"
    near_arm = c.z < 0.34 and seg_dist(Vector((abs(c.x), c.y, c.z)), ARM_TOP, ARM_BOTTOM) < 0.075
    # The arm's inner side touches the log: it faces the log (inwards), the log's own side faces out.
    faces_log = n is not None and n.x * (1 if c.x > 0 else -1) < -0.25 and abs(c.x) > LOG_HALF - 0.03
    # ...and its front and back edges next to the log face forwards/backwards, not out like the log side.
    arm_edge = n is not None and abs(c.x) > LOG_HALF - 0.015 and abs(n.x) < 0.6
    if near_arm and (abs(c.x) > LOG_HALF + 0.004 or faces_log or arm_edge):
        return "arm_r" if c.x < 0 else "arm_l"
    if c.y < 0.19 and 0.27 < c.z < MOUTH_Z and abs(c.x) < 0.16:
        return "jaw"
    return "head"


def classify_alien(c):
    ax = abs(c.x)
    d = Vector((WRIST[0] - SHOULDER[0], WRIST[1] - SHOULDER[1])).normalized()
    rel = Vector((ax - SHOULDER[0], c.z - SHOULDER[1]))
    along = rel.dot(d)
    perp = abs(rel.x * d.y - rel.y * d.x)
    if ax > 0.15 and c.z > 0.6 and along > -0.015 and perp < 0.065:
        return "arm_r" if c.x < 0 else "arm_l"
    if c.z > NECK_Z:
        if c.z < MOUTH_Z and c.y < -0.075 and abs(c.x) < 0.058:
            return "jaw"
        return "head"
    if c.z < 0.80:
        return "leg_r" if c.x < 0 else "leg_l"
    return "body"


# ---------------------------------------------------------------- import and label

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=SRC)
meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
select_only(meshes)
bpy.ops.object.parent_clear(type="CLEAR_KEEP_TRANSFORM")
bpy.ops.object.join()
hi = bpy.context.view_layer.objects.active
hi.name = "hi"
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
for o in list(bpy.context.scene.objects):
    if o.type != "MESH":
        bpy.data.objects.remove(o)

bm = bmesh.new()
bm.from_mesh(hi.data)
bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
bm.faces.ensure_lookup_table()
part_layer = bm.faces.layers.int.new("part")

bat_faces = set()
if NAME == "tung":
    # The bat slants from under the log (handle) forward and down to the ground in front of his feet.
    for f in bm.faces:
        c = f.calc_center_median()
        d = seg_dist(c, BAT_HANDLE, BAT_TIP)
        # ...including the top of the handle, which pokes out in front of the log's bottom edge.
        if (c.z < -0.29 and d < 0.085) or (c.z < -0.17 and c.y < 0.15 and d < 0.07):
            bat_faces.add(f.index)
    # Half-width of the log, measured at the back where no arm is in the way.
    LOG_HALF = max(abs(f.calc_center_median().x) for f in bm.faces
                   if -0.2 < f.calc_center_median().z < 0.25 and 0.43 < f.calc_center_median().y < 0.53)
    print("[import] log half width:", round(LOG_HALF, 4))
    print("[import] bat faces:", len(bat_faces))

counts = {}
for f in bm.faces:
    c = f.calc_center_median()
    p = classify_tung(c, f.index in bat_faces, f.normal) if NAME == "tung" else classify_alien(c)
    f[part_layer] = PART_IDS.index(p)
    counts[p] = counts.get(p, 0) + 1
print("[import] faces per part:", counts)

if NAME == "tung":
    # Bat from between his legs into his right hand: same angle, handle in the fist.
    # Cut the bat loose first so moving it cannot drag the legs or the log along.
    bat_list = [f for f in bm.faces if f[part_layer] == PART_IDS.index("bat")]
    bmesh.ops.split(bm, geom=bat_list)
    bat_verts = {v for f in bm.faces if f[part_layer] == PART_IDS.index("bat") for v in f.verts}
    handle = max(bat_verts, key=lambda v: v.co.z).co.copy()
    hand = Vector((LM["arm_r"].x, LM["arm_r"].y - 0.02, -0.2))
    for v in bat_verts:
        v.co += hand - handle

    # His arms were sculpted into the log, so where an arm lifts away (the kill-effect wind-up, swinging) the log shows
    # the carved arm. Cut the arms loose, drop the carved bits left on the log beside them, and patch the log there
    # with its own wood.
    head_id = PART_IDS.index("head")
    arm_ids = (PART_IDS.index("arm_r"), PART_IDS.index("arm_l"))
    bmesh.ops.split(bm, geom=[f for f in bm.faces if f[part_layer] in arm_ids])

    def by_arm(p, reach):
        return p.z < 0.36 and abs(p.x) > LOG_HALF - 0.08 and seg_dist(Vector((abs(p.x), p.y, p.z)), ARM_TOP, ARM_BOTTOM) < reach

    scrap = [f for f in bm.faces if f[part_layer] == head_id and by_arm(f.calc_center_median(), 0.095)]
    scrap_set = set(scrap)
    scrap_verts = {v for f in scrap for v in f.verts}
    # Press the carved bumps onto the log's own outer surface (its convex hull, from the log below the face), so the
    # side is smooth where the arm was, with no flaps.
    from mathutils.bvhtree import BVHTree
    hull_bm = bmesh.new()
    for f in bm.faces:
        c = f.calc_center_median()
        if f[part_layer] == head_id and f not in scrap_set and LOG_BOTTOM - 0.01 < c.z < 0.36 and c.y > 0.16:
            for v in f.verts:
                hull_bm.verts.new(v.co)
    bmesh.ops.convex_hull(hull_bm, input=hull_bm.verts)
    hull = BVHTree.FromBMesh(hull_bm)
    for v in scrap_verts:
        near = hull.find_nearest(v.co)[0]
        if near is not None:
            v.co = near
    # Close the holes the arms leave in the log: every open edge on the log's sides is fanned to a new point on the
    # log surface (one fan per hole), and those faces join the patch.
    open_edges = [e for e in bm.edges if len(e.link_faces) == 1 and e.link_faces[0][part_layer] == head_id
                  and abs((e.verts[0].co.x + e.verts[1].co.x) / 2) > LOG_HALF - 0.1]
    seen = set()
    filled = []
    for e0 in open_edges:
        if e0 in seen:
            continue
        group, stack = [], [e0]
        seen.add(e0)
        while stack:
            e = stack.pop()
            group.append(e)
            for v in e.verts:
                for e2 in v.link_edges:
                    if e2 not in seen and len(e2.link_faces) == 1 and e2.link_faces[0][part_layer] == head_id:
                        seen.add(e2)
                        stack.append(e2)
        verts = {v for e in group for v in e.verts}
        centre = sum((v.co for v in verts), Vector()) / len(verts)
        near = hull.find_nearest(centre)[0]
        hub = bm.verts.new(near if near is not None else centre)
        for e in group:
            try:
                f = bm.faces.new((e.verts[0], e.verts[1], hub))
            except ValueError:
                continue
            f[part_layer] = head_id
            filled.append(f)
    bmesh.ops.recalc_face_normals(bm, faces=filled)
    scrap += filled
    scrap_set.update(filled)
    scrap_verts = {v for f in scrap for v in f.verts}
    # Smooth the patch a little and keep it on the log surface, so it has no facets.
    for _ in range(4):
        bmesh.ops.smooth_vert(bm, verts=list(scrap_verts), factor=0.5, use_axis_x=True, use_axis_y=True, use_axis_z=True)
        for v in scrap_verts:
            near = hull.find_nearest(v.co)[0]
            if near is not None:
                v.co = near
    # The patch is painted with procedural wood (material slot WOOD_SLOT, added below): grain that runs up the log like
    # his, in his colours, and seamless because it is made in 3D rather than read from the texture.
    WOOD_SLOT = len(hi.data.materials)
    for f in scrap:
        f.material_index = WOOD_SLOT
    print("[import] log: patched %d carved faces, closed %d holes with %d faces" % (len(scrap) - len(filled), len(seen), len(filled)))
else:
    # The armpit webbing of the A-pose would hang in the air once the arms drop.
    body = PART_IDS.index("body")
    web = [f for f in bm.faces if f[part_layer] == body and abs(f.calc_center_median().x) > 0.195
           and 0.95 < f.calc_center_median().z < 1.38]
    bmesh.ops.delete(bm, geom=web, context="FACES")
    print("[import] removed armpit faces:", len(web))
    # A-pose -> arms hanging at the sides, turned about the shoulder (front-back axis).
    for side, pid in ((1, PART_IDS.index("arm_l")), (-1, PART_IDS.index("arm_r"))):
        pivot = Vector((side * SHOULDER[0], 0, SHOULDER[1]))
        rot = Matrix.Rotation(side * ARM_DROP, 4, "Y")
        arm = [f for f in bm.faces if f[part_layer] == pid]
        bmesh.ops.split(bm, geom=arm)  # so the body around the armpit is not dragged along
        verts = {v for f in bm.faces if f[part_layer] == pid for v in f.verts}
        for v in verts:
            v.co = pivot + (rot @ (v.co - pivot).to_4d()).to_3d()

bm.to_mesh(hi.data)
bm.free()

if NAME == "tung":
    # Procedural wood for the patched log sides (see WOOD_SLOT): light and dark bands from his own colours, grain
    # stretched up the log, a little noise so it is not stripy.
    wood = bpy.data.materials.new("patch_wood")
    wood.use_nodes = True
    nt = wood.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    coord = nt.nodes.new("ShaderNodeTexCoord")
    mapping = nt.nodes.new("ShaderNodeMapping")
    mapping.inputs["Scale"].default_value = (1.0, 9.0, 0.6)
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 3.0
    noise.inputs["Detail"].default_value = 6.0
    wave = nt.nodes.new("ShaderNodeTexWave")
    wave.bands_direction = "Y"
    wave.inputs["Scale"].default_value = 1.2
    wave.inputs["Distortion"].default_value = 2.5
    wave.inputs["Detail"].default_value = 3.0
    ramp = nt.nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].color = (0.36, 0.16, 0.06, 1)
    ramp.color_ramp.elements[1].color = (0.58, 0.30, 0.13, 1)
    ramp.color_ramp.elements[0].position = 0.25
    nt.links.new(coord.outputs["Object"], mapping.inputs["Vector"])
    nt.links.new(mapping.outputs["Vector"], wave.inputs["Vector"])
    nt.links.new(mapping.outputs["Vector"], noise.inputs["Vector"])
    nt.links.new(noise.outputs["Fac"], wave.inputs["Phase Offset"])
    nt.links.new(wave.outputs["Fac"], ramp.inputs["Fac"])
    nt.links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])
    hi.data.materials.append(wood)

# ---------------------------------------------------------------- mouth inside (and teeth)

def add_obj(obj, part):
    obj.data.attributes.new("part", "INT", "FACE")
    for i in range(len(obj.data.polygons)):
        obj.data.attributes["part"].data[i].value = PART_IDS.index(part)
    return obj


def ellipsoid(name, loc, size, mat, part):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=16, ring_count=10, location=loc)
    o = bpy.context.view_layer.objects.active
    o.name = name
    o.scale = size
    bpy.ops.object.transform_apply(scale=True)
    o.data.materials.append(mat)
    return add_obj(o, part)


def cone(name, loc, r, h, down, mat, part):
    bpy.ops.mesh.primitive_cone_add(vertices=6, radius1=r, radius2=0, depth=h, location=loc,
                                    rotation=(math.pi if down else 0, 0, 0))
    o = bpy.context.view_layer.objects.active
    o.name = name
    o.data.materials.append(mat)
    return add_obj(o, part)


extras = []
if NAME == "tung":
    dark = flat("mouth", (0.08, 0.02, 0.015), 0.9)
    extras.append(ellipsoid("mouth", (0, 0.20, MOUTH_Z - 0.01), (0.1, 0.05, 0.035), dark, "head"))
else:
    gum = flat("gum", (0.32, 0.04, 0.05), 0.6)
    tooth = flat("tooth", (0.86, 0.83, 0.72), 0.35)
    extras.append(ellipsoid("mouth", (0, -0.118, MOUTH_Z - 0.01), (0.046, 0.036, 0.026), gum, "head"))
    # A wide row of sharp teeth on each lip, like the alien in the clip.
    for i in range(11):
        x = -0.04 + i * 0.008
        y = -0.146 + 8.0 * x * x
        extras.append(cone("tu%d" % i, (x, y, MOUTH_Z - 0.003), 0.0052, 0.017, True, tooth, "head"))
        extras.append(cone("tl%d" % i, (x * 0.9, y + 0.003, MOUTH_Z - 0.008), 0.0048, 0.014, False, tooth, "jaw"))
select_only([hi] + extras)
bpy.context.view_layer.objects.active = hi
bpy.ops.object.join()

# ---------------------------------------------------------------- normalise: feet on the ground, scaled, centred

zs = [v.co.z for v in hi.data.vertices]
lo_z, hi_z = min(zs), max(zs)
scale = HEIGHT / (hi_z - lo_z)
centre_y = LM["body"].y
norm = Matrix.Scale(scale, 4) @ Matrix.Translation((0, -centre_y, -lo_z))
hi.data.transform(norm)
LM = {k: norm @ v for k, v in LM.items()}

# ---------------------------------------------------------------- low-poly copy per part, joined

def tri_count(obj):
    return sum(len(p.vertices) - 2 for p in obj.data.polygons)


lo = hi.copy()
lo.data = hi.data.copy()
lo.name = "lo"
bpy.context.collection.objects.link(lo)
ratio = min(1.0, BUDGET / max(1, tri_count(hi)))
select_only([lo])
mod = lo.modifiers.new("dec", "DECIMATE")
mod.ratio = ratio
bpy.ops.object.modifier_apply(modifier="dec")
bpy.ops.object.shade_smooth()
print("[import] %s: %d -> %d triangles" % (NAME, tri_count(hi), tri_count(lo)))

# ---------------------------------------------------------------- bake hi -> lo onto one texture

img = bpy.data.images.new(NAME + "_col", TEX_SIZE, TEX_SIZE, alpha=False)
ao = bpy.data.images.new(NAME + "_ao", TEX_SIZE, TEX_SIZE, alpha=False)
uv = lo.data.uv_layers.new(name="bake")
lo.data.uv_layers.active = uv
select_only([lo])
bpy.ops.object.mode_set(mode="EDIT")
bpy.ops.mesh.select_all(action="SELECT")
bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=0.003)
bpy.ops.uv.pack_islands(margin=0.003)
bpy.ops.object.mode_set(mode="OBJECT")

# The low-poly copy gets its own materials, each with the bake target selected.
for i, slot in enumerate(lo.material_slots):
    m = slot.material.copy()
    lo.material_slots[i].link = "OBJECT"
    lo.material_slots[i].material = m

scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.cycles.device = "CPU"
scene.cycles.samples = 8
scene.render.bake.margin = 8


def target(image):
    for slot in lo.material_slots:
        nt = slot.material.node_tree
        node = nt.nodes.get("bake_target") or nt.nodes.new("ShaderNodeTexImage")
        node.name = "bake_target"
        node.image = image
        nt.nodes.active = node


# Split both copies into one object per part, then bake each low-poly part only from its own high-poly part, so a
# hand resting against the log cannot pick up the log's texture.
def split(src, suffix):
    attr = src.data.attributes["part"]
    out = {}
    for pid, pname in enumerate(PART_IDS):
        faces = {i for i, a in enumerate(attr.data) if a.value == pid}
        if not faces:
            continue
        o = src.copy()
        o.data = src.data.copy()
        o.name = pname + suffix
        bpy.context.collection.objects.link(o)
        bm = bmesh.new()
        bm.from_mesh(o.data)
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.index not in faces], context="FACES")
        bm.to_mesh(o.data)
        bm.free()
        out[pname] = o
    src.hide_render = True
    src.hide_set(True)
    return out


hi_parts = split(hi, "_hi")
lo_parts = split(lo, "")
scene.render.bake.use_clear = False
target(img)
for pname, o in lo_parts.items():
    for h in hi_parts.values():
        h.hide_render = h is not hi_parts[pname]
    select_only([hi_parts[pname], o])
    bpy.context.view_layer.objects.active = o
    bpy.ops.object.bake(type="DIFFUSE", pass_filter={"COLOR"}, use_selected_to_active=True, cage_extrusion=0.02,
                        max_ray_distance=0.06)
target(ao)
scene.cycles.samples = 48
for h in hi_parts.values():
    h.hide_render = True  # otherwise the AO rays hit the coincident high-poly copy
# Each part alone: parts move in game (an arm lifts off the log), so one part must not shadow another.
for pname, o in lo_parts.items():
    for other in lo_parts.values():
        other.hide_render = other is not o
    select_only([o])
    bpy.ops.object.bake(type="AO")
for o in lo_parts.values():
    o.hide_render = False

col = list(img.pixels)
occ = list(ao.pixels)
for i in range(0, len(col), 4):
    k = 0.5 + 0.5 * occ[i]
    r, g, b = col[i] * k, col[i + 1] * k, col[i + 2] * k
    if NAME == "alien":
        # Lighter, olive-grey skin like the alien in the DrDonut clip (the source is a dark mossy green).
        lum = 0.3 * r + 0.59 * g + 0.11 * b
        r, g, b = (r * 0.35 + lum * 0.65) * 1.9 + 0.035, (g * 0.35 + lum * 0.65) * 1.9 + 0.045, (b * 0.35 + lum * 0.65) * 1.6 + 0.02
    col[i], col[i + 1], col[i + 2] = min(1, r), min(1, g), min(1, b)
img.pixels = col

parts = {pname: (o, LM.get(pname, LM["body"])) for pname, o in lo_parts.items()}

# ---------------------------------------------------------------- export
# .tsm (big-endian): b"TSM1", int partCount, then per part: short nameLen, name (UTF-8), float pivotX, pivotY, pivotZ,
# int vertexCount (3 per triangle), then per vertex: float x, y, z, float u, v, byte nx, ny, nz, byte 0.
# Minecraft axes: Y up, character facing +Z (Blender: Z up, facing -Y).

models = os.path.join(RES_DIR, "assets", "tungsahur", "models")
textures = os.path.join(RES_DIR, "assets", "tungsahur", "textures", "entity")
os.makedirs(models, exist_ok=True)
os.makedirs(textures, exist_ok=True)
img.filepath_raw = os.path.join(textures, NAME + ".png")
img.file_format = "PNG"
img.save()


def to_mc(v):
    return (v[0], v[2], -v[1])


out = bytearray(b"TSM1")
out += struct.pack(">i", len(parts))
total = 0
for pname, (obj, pivot) in parts.items():
    mesh = obj.data
    mesh.calc_loop_triangles()
    uvd = mesh.uv_layers["bake"].data
    normals = mesh.corner_normals
    verts = bytearray()
    count = 0
    for tri in mesh.loop_triangles:
        for li in tri.loops:
            loop = mesh.loops[li]
            p = to_mc(mesh.vertices[loop.vertex_index].co)
            n = to_mc(normals[li].vector.normalized())
            u, v = uvd[li].uv
            verts += struct.pack(">fffffbbbb", p[0], p[1], p[2], u, 1.0 - v,
                                 int(round(n[0] * 127)), int(round(n[1] * 127)), int(round(n[2] * 127)), 0)
            count += 1
    nb = pname.encode("utf-8")
    out += struct.pack(">h", len(nb)) + nb
    out += struct.pack(">fff", *to_mc(pivot))
    out += struct.pack(">i", count) + verts
    total += count // 3
    print("[import] %s.%s: %d triangles, pivot %s" % (NAME, pname, count // 3, tuple(round(c, 3) for c in to_mc(pivot))))
with open(os.path.join(models, NAME + ".tsm"), "wb") as f:
    f.write(out)
print("[import] %s: %d triangles, %d KB" % (NAME, total, len(out) // 1024))

# ---------------------------------------------------------------- previews: parts in colours, and textured

os.makedirs(PREVIEW_DIR, exist_ok=True)
scene.render.engine = "BLENDER_EEVEE"
scene.render.resolution_x = 600
scene.render.resolution_y = 800
world = bpy.data.worlds.new("w")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.75, 0.78, 0.82, 1)
world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.7
scene.world = world
bpy.ops.object.light_add(type="SUN", rotation=(math.radians(50), math.radians(10), math.radians(-30)))
bpy.context.view_layer.objects.active.data.energy = 3.5
bpy.ops.object.camera_add()
cam = bpy.context.view_layer.objects.active
scene.camera = cam
cam.data.type = "ORTHO"
cam.data.ortho_scale = HEIGHT * 1.15

tex_mat = bpy.data.materials.new("tex")
tex_mat.use_nodes = True
nt = tex_mat.node_tree
t = nt.nodes.new("ShaderNodeTexImage")
t.image = img
uvn = nt.nodes.new("ShaderNodeUVMap")
uvn.uv_map = "bake"
nt.links.new(uvn.outputs["UV"], t.inputs["Vector"])
nt.links.new(t.outputs["Color"], nt.nodes["Principled BSDF"].inputs["Base Color"])
palette = [(0.9, 0.2, 0.2), (0.2, 0.6, 0.95), (1, 0.85, 0.1), (0.2, 0.8, 0.3), (0.8, 0.3, 0.9), (1, 0.5, 0.1),
           (0.1, 0.8, 0.8), (0.95, 0.95, 0.95)]


def shoot(tag, mats):
    for pname, (o, _) in parts.items():
        o.data.materials.clear()
        o.data.materials.append(mats(pname))
        for s in o.material_slots:
            s.link = "DATA"
    for label, a in (("front", 0), ("side", 90)):
        r = math.radians(a)
        cam.location = (math.sin(r) * 8, -math.cos(r) * 8, HEIGHT / 2)
        cam.rotation_euler = (math.radians(90), 0, r)
        scene.render.filepath = os.path.join(PREVIEW_DIR, "%s_%s_%s.png" % (NAME, tag, label))
        bpy.ops.render.render(write_still=True)


part_mats = {p: flat("p_" + p, palette[i]) for i, p in enumerate(PART_IDS)}
shoot("parts", lambda p: part_mats[p])
shoot("tex", lambda p: tex_mat)
# Mouth open, to check the jaw.
jaw = parts.get("jaw")
if jaw:
    o, piv = jaw
    o.matrix_world = Matrix.Translation(piv) @ Matrix.Rotation(math.radians(22), 4, "X") @ Matrix.Translation(-piv)
    cam.location = (0, -8, LM["jaw"].z)
    cam.rotation_euler = (math.radians(90), 0, 0)
    cam.data.ortho_scale = 0.6
    scene.render.filepath = os.path.join(PREVIEW_DIR, "%s_mouth_open.png" % NAME)
    bpy.ops.render.render(write_still=True)

# Arm raised (the kill-effect wind-up), to check the body where the arm normally hangs.
arm = parts.get("arm_r")
if arm:
    o, piv = arm
    o.matrix_world = Matrix.Translation(piv) @ Matrix.Rotation(math.radians(150), 4, "X") @ Matrix.Translation(-piv)
    bat = parts.get("bat")
    if bat:
        bat[0].matrix_world = o.matrix_world
    if jaw:
        jaw[0].matrix_world = Matrix.Identity(4)
    cam.data.ortho_scale = HEIGHT * 1.15
    for label, a in (("side_r", -90), ("front", 0)):
        r = math.radians(a)
        cam.location = (math.sin(r) * 8, -math.cos(r) * 8, HEIGHT / 2)
        cam.rotation_euler = (math.radians(90), 0, r)
        scene.render.filepath = os.path.join(PREVIEW_DIR, "%s_arm_up_%s.png" % (NAME, label))
        bpy.ops.render.render(write_still=True)
