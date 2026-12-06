"""Extract native model-space ray receivers without hero-specific geometry.

The caller supplies authenticated CASC model bytes. Only shapes mounted through
104319's ray-receiver mesh holder are selected; character hurt shapes and mover
hulls on the same model remain independent. Raw resource policy is preserved.
"""

import hashlib
import math
import json
import re
from pathlib import Path
import xml.etree.ElementTree as ET

NS = "{https://yretenai.com/dragonml/v1}"
RAY_MESH_HOLDER = 0x00066F4C
DEFINITION_TABLES = ("bodies", "entities", "persistent_projectiles")
IDENTITY = (1.,0.,0.,0., 0.,1.,0.,0., 0.,0.,1.,0., 0.,0.,0.,1.)


def _tag(element):
    return element.tag.rsplit("}",1)[-1]


def _ref(component, field):
    return next((node.attrib["GUID"] for node in component.iter()
                 if node.get(NS + "name") == field and "GUID" in node.attrib),None)


def receiver_model_refs(bundle, xml):
    """Return definition -> (model file GUID, receiver file GUID) from source XML."""
    result = {}
    definitions = set().union(*(bundle.get(table,{}) for table in DEFINITION_TABLES))
    for guid in sorted(definitions):
        path = Path(xml) / "003" / f"{int(guid,16) & 0xFFFFFFFFFFFF:012X}.003.xml"
        if not path.is_file():
            raise ValueError(f"Missing native entity XML for {guid}")
        source = ET.parse(path).getroot()
        receivers = [item for item in source.iter() if _tag(item) == "STURayCastReceiverComponent"]
        models = [item for item in source.iter() if _tag(item) == "STUModelComponent"]
        receiver = next((value for item in receivers if (value := _ref(item,"m_raycastReceiver"))),None)
        model = next((value for item in models if (value := _ref(item,"m_model"))),None)
        if receiver and model:
            result[guid] = (model,receiver)
    return result


def _result(node):
    return int(node.get("m_flags","0")) if node is not None else None


def receiver_policy(path):
    source = ET.parse(path).getroot()
    defaults = next((node for node in source if node.get(NS+"name") == "m_DE3392C3"),None)
    overrides = []
    for node in source.iter():
        if _tag(node) != "STURayCastReceiverOverride":
            continue
        queries = [item.attrib["GUID"] for item in node.iter() if "GUID" in item.attrib]
        fields = {item.get(NS+"name"):item for item in node}
        overrides.append({"queries":queries,
                          "m_8EB25F67":_result(fields.get("m_8EB25F67")),
                          "m_C258455A":_result(fields.get("m_C258455A"))})
    return {"default_flags":_result(defaults) or 0,"overrides":overrides}


def model_receiver_triangles(data, props):
    bones = props.model_reference_bones(data)
    pose = props.ModelPose.from_local_bones({},bones,IDENTITY,{})
    triangles = []
    for stu,_wrapper,shape,holder,bone in props._model_shape_descriptors(data):
        if stu.hashes[holder] != RAY_MESH_HOLDER:
            continue
        geometry = props._shape_geometry(stu,shape,holder,0xFFFF)
        if geometry is None:
            continue
        matrix = IDENTITY if bone is None else pose.bone_matrix(bone)
        if matrix is None:
            raise ValueError(f"Receiver shape lacks reference bone {bone}")
        def point(vertex):
            x,y,z = vertex
            return [matrix[i]*x+matrix[4+i]*y+matrix[8+i]*z+matrix[12+i] for i in range(3)]
        for a,b,c,_mask in props.shape_triangles(geometry):
            triangle = [point(a),point(b),point(c)]
            if not all(math.isfinite(v) for vertex in triangle for v in vertex):
                raise ValueError("Nonfinite native receiver triangle")
            triangles.append(triangle)
    return triangles


def import_raycast_receivers(bundle, xml, read_model, props, *, resource_roots=()):
    """Attach receivers to every matching catalog record and return imported GUIDs.

    read_model accepts a .00C filename GUID and returns verified installed bytes.
    A missing receiver resource or model is an explicit extraction failure.
    Models without the native receiver mesh holder do not gain a fallback hull.
    """
    imported = set()
    models = {}
    records = {}
    for guid,(model,resource) in receiver_model_refs(bundle,xml).items():
        if model not in models:
            data = read_model(model)
            models[model] = (model_receiver_triangles(data,props),hashlib.sha256(data).hexdigest())
        triangles,sha256 = models[model]
        if not triangles:
            continue
        roots = [Path(xml)/"098",*(Path(path) for path in resource_roots)]
        path = next((root/(resource+".xml") for root in roots if (root/(resource+".xml")).is_file()),None)
        if path is None:
            raise ValueError(f"Missing native ray receiver resource {resource}")
        record = {"model":model,"resource":resource,"model_sha256":sha256,
                  "triangles":triangles,**receiver_policy(path)}
        records[guid] = record
        imported.add(guid)
    # Publish only after every required model and policy decoded successfully.
    # Rebuilding from new authored data also retires any stale receiver shape.
    for table in DEFINITION_TABLES:
        for guid, definition in bundle.get(table, {}).items():
            if guid in records:
                definition["raycast_receiver"] = records[guid]
            else:
                definition.pop("raycast_receiver", None)
    bundle["raycast_receiver_metadata"] = {
        "version": 1, "build": 104319,
        "definition_catalog_sha256": receiver_catalog_sha256(bundle),
        "imported": sorted(imported),
    }
    return imported


def model_asset_guid(filename):
    """Convert the pinned00C file name to the native0D00 model asset GUID."""
    if not isinstance(filename, str) or not re.fullmatch(r"[0-9A-Fa-f]{12}\.00C", filename):
        raise ValueError(f"Invalid native receiver model file GUID: {filename!r}")
    return 0x0D00000000000000 | int(filename.split(".")[0], 16)


def receiver_catalog_sha256(bundle):
    catalog = {table: sorted(bundle.get(table, {})) for table in DEFINITION_TABLES}
    return hashlib.sha256(json.dumps(catalog, separators=(",", ":"), sort_keys=True).encode()).hexdigest()


def receiver_metadata_issue(bundle):
    """Require complete extraction coverage, invalidated when definitions change."""
    metadata = bundle.get("raycast_receiver_metadata")
    if not isinstance(metadata, dict) or metadata.get("version") != 1 or metadata.get("build") != 104319:
        return "Missing native ray receiver extraction metadata"
    if metadata.get("definition_catalog_sha256") != receiver_catalog_sha256(bundle):
        return "Native ray receiver metadata does not cover the current definition catalog"
    actual = set()
    for table in DEFINITION_TABLES:
        for guid, definition in bundle.get(table, {}).items():
            receiver = definition.get("raycast_receiver")
            if receiver is None:
                continue
            actual.add(guid)
            if not isinstance(receiver, dict):
                return f"Invalid native ray receiver metadata for {guid}"
            flags = receiver.get("default_flags")
            triangles = receiver.get("triangles")
            digest = receiver.get("model_sha256")
            if (type(flags) is not int or not 0 <= flags <= 0xFFFFFFFF
                    or not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest)
                    or not isinstance(triangles, list) or not triangles):
                return f"Invalid native ray receiver policy or mesh for {guid}"
            for triangle in triangles:
                if (not isinstance(triangle, list) or len(triangle) != 3
                        or any(not isinstance(vertex, list) or len(vertex) != 3
                               or any(type(v) not in (float, int) or not math.isfinite(v) for v in vertex)
                               for vertex in triangle)):
                    return f"Invalid native ray receiver triangle for {guid}"
    if metadata.get("imported") != sorted(actual):
        return "Native ray receiver inventory differs from the extracted definition records"
    return None
