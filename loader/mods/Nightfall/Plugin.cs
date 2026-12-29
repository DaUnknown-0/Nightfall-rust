// Loader only: BepInEx needs a .NET plugin, the mod itself is native/nightfall.dll. Copyright (C) 2026 DaUnknown-0, GPL-3.0-or-later.
using System.Collections.Generic;
using System.Linq;
using BepInEx;
using BepInEx.Configuration;
using HarmonyLib;

namespace Nightfall;

[BepInPlugin("com.tormod.nightfall", "Nightfall", "0.4.1.10")]
[BepInProcess("Among Us.exe")]
[BepInDependency("me.eisbison.theotherroles", BepInDependency.DependencyFlags.SoftDependency)]
public class NightfallPlugin : TorRust.RustPlugin
{
    protected override string Native => "nightfall";

    public override void Load()
    {
        // settings of the old way to draw, nothing reads them any more
        if (AccessTools.Property(typeof(ConfigFile), "OrphanedEntries")?.GetValue(Config) is Dictionary<ConfigDefinition, string> old)
        {
            var gone = old.Keys.Where(k => k.Section == "Look" && k.Key is "RenderWidth" or "GpuWorld").ToList();
            foreach (var k in gone) old.Remove(k);
            if (gone.Count > 0) Config.Save();
        }
        base.Load();
    }
}
