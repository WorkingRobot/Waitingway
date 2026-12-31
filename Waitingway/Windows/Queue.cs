using Dalamud.Interface.Windowing;
using System;
using Waitingway.Utils;
using Waitingway.Api.Login;
using Dalamud.Bindings.ImGui;

namespace Waitingway.Windows;

public sealed class Queue : Window, IDisposable
{
    private const ImGuiWindowFlags WindowFlags =
        ImGuiWindowFlags.NoFocusOnAppearing |
        ImGuiWindowFlags.NoDecoration |
        ImGuiWindowFlags.NoSavedSettings |
        ImGuiWindowFlags.AlwaysAutoResize;

    public Queue() : base("Waitingway Queue", WindowFlags)
    {
        IsOpen = true;

        Service.WindowSystem.AddWindow(this);
    }

    public override bool DrawConditions()
    {
        if (Service.LoginTracker.CurrentState == LoginQueueTracker.QueueState.NotQueued)
            return false;

        if (Service.LoginTracker.CurrentRecap?.CurrentPosition is null)
            return false;

        var addon = Service.GameGui.GetAddonByName("SelectOk");
        if (addon.IsNull)
            return false;

        var addon2 = Service.GameGui.GetAddonByName("SelectYesno");
        if (!addon2.IsNull)
            addon = addon2;

        if (!addon.IsReady || !addon.IsVisible)
            return false;

        Position = new(addon.X, addon.Y + addon.ScaledHeight - (10 * addon.Scale));
        Size = new(addon.ScaledWidth, 0);
        return true;
    }

    public override void Draw()
    {
        var now = DateTime.UtcNow;

        var recap = Service.LoginTracker.CurrentRecap ?? throw new InvalidOperationException("Recap is null");
        var position = recap.CurrentPosition ?? throw new InvalidOperationException("Current position is null");
        var eta = recap.EstimatedEndTime - now;
        var elapsed = now - recap.StartTime;

        ImGui.TextUnformatted($"Your position: {position.PositionNumber}");
        ImGui.TextUnformatted($"Elapsed: {elapsed.ToString(Log.GetTimeSpanFormat(elapsed))}");

        if (eta.Ticks > 0)
            ImGui.TextUnformatted($"Estimated time remaining: {eta.ToString(Log.GetTimeSpanFormat(eta))}");
        else
            ImGui.TextUnformatted("Estimated time remaining: Soon");

        if (!Service.Configuration.HideIdentifyTimer)
        {
            switch (Service.LoginTracker.CurrentState)
            {
                case LoginQueueTracker.QueueState.SentIdentify:
                    ImGui.TextUnformatted("Status: Updating position");
                    break;
                case LoginQueueTracker.QueueState.WaitingForNextIdentify:
                    if (LoginQueueTracker.NextIdentifyTime is { } ttu && ttu > TimeSpan.Zero)
                        ImGui.TextUnformatted($"Next update in: {ttu.ToString(Log.GetTimeSpanFormat(ttu))}");
                    else
                        ImGui.TextUnformatted("Next update in: Unknown");
                    break;
                default:
                    ImGui.TextUnformatted($"Status: {Service.LoginTracker.CurrentState}");
                    break;
            }
        }
    }

    public void Dispose()
    {
        Service.WindowSystem.RemoveWindow(this);
    }
}
