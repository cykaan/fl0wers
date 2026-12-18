// SPDX-License-Identifier: MIT
// Fl0wers -> Unity level import (editor only).
//
// 1. Install a glTF importer: Unity glTFast (com.unity.cloud.gltfast) or UnityGLTF.
// 2. Copy this whole folder into Assets/ (keep Editor/ as it is) and let Unity import level.glb.
// 3. Tools > Fl0wers > Import Level..., then pick fl0wers_unity.json.
//
// It adds a "Fl0wers" object to the open scene: the level (static, with mesh colliders for
// walking) and empty objects with a Fl0wersMarker component for spawns, cover, loot and rooms.
// For AI paths add a NavMeshSurface (AI Navigation package) to "Fl0wers" and press Bake.
// Running it again replaces the previous "Fl0wers" object.
#if UNITY_EDITOR
using System.Collections.Generic;
using System.IO;
using UnityEditor;
using UnityEngine;

public static class Fl0wersImporter
{
    [System.Serializable] class Box { public float[] min; public float[] max; }
    [System.Serializable] class Mark { public float[] pos; public float yaw; public string kind; public long way; }
    [System.Serializable] class Room { public float[] centre; public string kind; public long way; }
    [System.Serializable] class Manifest
    {
        public string glb; public string attribution; public string fl0wers;
        public Box ground_bounds;
        public List<Mark> spawns; public List<Mark> cover; public List<Mark> loot; public List<Room> rooms;
        public List<string> no_collision;
    }

    [MenuItem("Tools/Fl0wers/Import Level...")]
    static void Import()
    {
        string path = EditorUtility.OpenFilePanel("Fl0wers manifest", Application.dataPath, "json");
        if (string.IsNullOrEmpty(path)) return;
        var man = JsonUtility.FromJson<Manifest>(File.ReadAllText(path));
        string full = Path.GetFullPath(Path.Combine(Path.GetDirectoryName(path), man.glb ?? "level.glb"));
        string assets = Path.GetFullPath(Application.dataPath);
        if (!full.StartsWith(assets))
        {
            EditorUtility.DisplayDialog("Fl0wers", "Put the Fl0wers folder inside Assets/ first.", "OK");
            return;
        }
        string assetPath = "Assets" + full.Substring(assets.Length).Replace('\\', '/');
        var prefab = AssetDatabase.LoadAssetAtPath<GameObject>(assetPath);
        if (prefab == null)
        {
            EditorUtility.DisplayDialog("Fl0wers", "Unity has not imported " + assetPath + ". Is glTFast or UnityGLTF installed?", "OK");
            return;
        }

        var old = GameObject.Find("Fl0wers");
        if (old != null) Undo.DestroyObjectImmediate(old);
        var top = new GameObject("Fl0wers");
        Undo.RegisterCreatedObjectUndo(top, "Fl0wers import");
        var credit = top.AddComponent<Fl0wersMarker>();
        credit.category = "credit";
        credit.madeWith = "Made with Fl0wers " + man.fl0wers;

        var level = (GameObject)PrefabUtility.InstantiatePrefab(prefab);
        level.name = "Level";
        level.transform.SetParent(top.transform, false);
        foreach (var t in level.GetComponentsInChildren<Transform>(true)) t.gameObject.isStatic = true;
        // paint, patches, wires and tree crowns get no collider (the manifest's no_collision):
        // as walkable faces they would only overlap the road or ground under them
        var quiet = new HashSet<string>(man.no_collision ?? new List<string>());
        foreach (var mf in level.GetComponentsInChildren<MeshFilter>(true))
        {
            if (Quiet(quiet, mf.gameObject.name) || (mf.transform.parent != null && Quiet(quiet, mf.transform.parent.name)))
                continue;
            var mc = mf.gameObject.AddComponent<MeshCollider>();
            mc.sharedMesh = mf.sharedMesh;
        }

        float flip = CheckLanding(level, man);
        int n = 0;
        n += Place(top, "Spawns", "spawn", man.spawns, flip, 1.0f);
        n += Place(top, "Cover", "cover", man.cover, flip, 0f);
        n += Place(top, "Loot", "loot", man.loot, flip, 0f);
        var rooms = new List<Mark>();
        if (man.rooms != null)
            foreach (var r in man.rooms) rooms.Add(new Mark { pos = r.centre, yaw = 0, kind = r.kind, way = r.way });
        n += Place(top, "Rooms", "room", rooms, flip, 0f);
        Debug.Log("[Fl0wers] placed the level and " + n + " markers. Map data: " + man.attribution);
    }

    // a part's name without the "__<cell>" a level split into cells adds
    static bool Quiet(HashSet<string> quiet, string name)
    {
        int cut = name.IndexOf("__", System.StringComparison.Ordinal);
        return quiet.Contains(cut < 0 ? name : name.Substring(0, cut));
    }

    static int Place(GameObject top, string folder, string category, List<Mark> items, float flip, float lift)
    {
        if (items == null) return 0;
        var parent = new GameObject(folder);
        parent.transform.SetParent(top.transform, false);
        int i = 0;
        foreach (var m in items)
        {
            var go = new GameObject(folder + "_" + m.kind + "_" + i++);
            go.transform.SetParent(parent.transform, false);
            go.transform.localPosition = new Vector3(m.pos[0] * flip, m.pos[1] + lift, m.pos[2]);
            go.transform.localRotation = Quaternion.Euler(0, flip > 0 ? m.yaw : -m.yaw, 0);
            var mk = go.AddComponent<Fl0wersMarker>();
            mk.category = category; mk.kind = m.kind; mk.way = m.way;
        }
        return i;
    }

    // glTFast and UnityGLTF both negate glTF x; if an importer does not, mirror the markers.
    static float CheckLanding(GameObject level, Manifest man)
    {
        if (man.ground_bounds == null || man.ground_bounds.min == null) return 1f;
        Renderer ground = null;
        foreach (var r in level.GetComponentsInChildren<Renderer>(true))
            if (r.gameObject.name == "ground") ground = r;
        if (ground == null) return 1f;
        var b = man.ground_bounds;
        float wx = (b.min[0] + b.max[0]) / 2f, wz = (b.min[2] + b.max[2]) / 2f;
        var c = ground.bounds.center;
        float tol = Mathf.Max(2f, 0.02f * ground.bounds.size.x);
        if (Mathf.Abs(c.x - wx) < tol && Mathf.Abs(c.z - wz) < tol)
        {
            Debug.Log("[Fl0wers] ground landed where expected; markers line up");
            return 1f;
        }
        if (Mathf.Abs(c.x + wx) < tol && Mathf.Abs(c.z - wz) < tol)
        {
            Debug.LogWarning("[Fl0wers] this importer kept glTF x as is; mirroring marker x to match");
            return -1f;
        }
        Debug.LogWarning("[Fl0wers] ground centre " + c + " differs from the manifest; markers may be offset");
        return 1f;
    }
}
#endif
