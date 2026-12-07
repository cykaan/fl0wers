// SPDX-License-Identifier: MIT
using UnityEngine;

/// A Fl0wers gameplay point: a spawn, cover, loot or room marker placed by the importer.
/// Find them at run time with FindObjectsByType<Fl0wersMarker>(FindObjectsSortMode.None).
public class Fl0wersMarker : MonoBehaviour
{
    /// "spawn", "cover", "loot" or "room".
    public string category;
    /// Loot table (shop, home, workshop, office, public, landmark), cover side or room kind.
    public string kind;
    /// OSM way id of the building it belongs to (0 when none).
    public long way;

    void OnDrawGizmos()
    {
        Gizmos.color = category == "spawn" ? Color.green
            : category == "cover" ? Color.yellow
            : category == "loot" ? Color.cyan : Color.magenta;
        Gizmos.DrawWireSphere(transform.position + Vector3.up * 0.5f, 0.4f);
        Gizmos.DrawLine(transform.position + Vector3.up * 0.5f, transform.position + Vector3.up * 0.5f + transform.forward);
    }
}
