// What other mods, as long as they are C#, look up in this assembly by reflection or in the AppDomain (names and signatures are fixed).
// Copyright (C) 2026 DaUnknown-0, GPL-3.0-or-later.
using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Nightfall;

/// <summary>TOR - Forgotten Fixes puts the option under the name of this mod.</summary>
public static class NightfallOptions { public const int OptionId = 1700; }

/// <summary>Unknown's Smokescreen: culling mask of the game camera without the view, int.MinValue while the view is down.</summary>
public static class NightfallView { public static int savedCullingMask = int.MinValue; }

/// <summary>
/// The picture of this frame once more, as a Crewmate without a role would see it: AppDomain "Nightfall.PublicPicture".
/// Light radius of a Crewmate, colour of the glove or null, what viewers must not see; gives the ordinary picture when there is nothing to
/// hide, and null when there is none.
/// </summary>
internal static unsafe class PublicPicture
{
    private static delegate* unmanaged[Stdcall]<float, float*, IntPtr, IntPtr> picture;
    private static Func<Renderer, bool> hidden;

    /// <summary>Called by the native part.</summary>
    public static void Offer(int code)
    {
        picture = (delegate* unmanaged[Stdcall]<float, float*, IntPtr, IntPtr>)code;
        AppDomain.CurrentDomain.SetData("Nightfall.PublicPicture", (Func<float, float[], Func<Renderer, bool>, Texture>)Picture);
    }
    private static Texture Picture(float crewRadius, float[] glove, Func<Renderer, bool> ask)
    {
        if (ask == null) return null;
        hidden = ask;
        try
        {
            fixed (float* g = glove is { Length: >= 3 } ? glove : null)
                return picture(crewRadius, g, (IntPtr)(delegate* unmanaged[Stdcall]<IntPtr, int>)&Hidden) is var p && p != IntPtr.Zero ? new Texture(p) : null;
        }
        finally { hidden = null; }
    }
    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvStdcall) })]
    private static int Hidden(IntPtr renderer) { try { return hidden(new Renderer(renderer)) ? 1 : 0; } catch { return 1; } }
}
