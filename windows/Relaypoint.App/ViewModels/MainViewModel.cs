using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Runtime.CompilerServices;
using Microsoft.UI.Dispatching;
using Relaypoint.Core;
using Relaypoint.Core.Models;

namespace Relaypoint.App.ViewModels;

public sealed class MainViewModel : INotifyPropertyChanged, IDisposable
{
    private readonly RelaypointEngineClient _client;
    private readonly DispatcherQueue _dispatcherQueue;
    private bool _drainScheduled;

    public ObservableCollection<ServerSnapshot> Servers { get; } = new();
    public ObservableCollection<ChatMessage> ActiveMessages { get; } = new();
    public ObservableCollection<MemberInfo> ActiveMembers { get; } = new();
    public ObservableCollection<RawIrcEntry> ActiveRawLog { get; } = new();

    private ServerSnapshot? _selectedServer;
    public ServerSnapshot? SelectedServer
    {
        get => _selectedServer;
        set
        {
            if (_selectedServer != value)
            {
                _selectedServer = value;
                OnPropertyChanged();
                RefreshInspectorAndLogs();
            }
        }
    }

    private BufferSnapshot? _selectedBuffer;
    public BufferSnapshot? SelectedBuffer
    {
        get => _selectedBuffer;
        set
        {
            if (_selectedBuffer != value)
            {
                _selectedBuffer = value;
                OnPropertyChanged();
                SyncActiveBufferCollections();
            }
        }
    }

    private ServerInspectorSnapshot? _selectedInspector;
    public ServerInspectorSnapshot? SelectedInspector
    {
        get => _selectedInspector;
        private set
        {
            _selectedInspector = value;
            OnPropertyChanged();
        }
    }

    private string _commandInput = string.Empty;
    public string CommandInput
    {
        get => _commandInput;
        set
        {
            _commandInput = value;
            OnPropertyChanged();
        }
    }

    public MainViewModel(DispatcherQueue dispatcherQueue)
    {
        _dispatcherQueue = dispatcherQueue;
        string appData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        string dbPath = Path.Combine(appData, "Relaypoint", "relaypoint.db");

        _client = new RelaypointEngineClient(
            new EngineConfig(dbPath, Environment.UserName),
            ScheduleDrain
        );

        ReloadSnapshot();
    }

    public void ReloadSnapshot()
    {
        var snap = _client.GetSnapshot();
        Servers.Clear();
        foreach (var srv in snap.Servers)
        {
            Servers.Add(srv);
        }
        SelectedServer = Servers.FirstOrDefault();
        SelectedBuffer = SelectedServer?.Buffers.FirstOrDefault(b => b.Kind == "channel")
            ?? SelectedServer?.Buffers.FirstOrDefault();
    }

    public void SendInput()
    {
        if (SelectedServer is null || SelectedBuffer is null) return;
        string text = CommandInput.Trim();
        if (string.IsNullOrEmpty(text)) return;

        _client.Dispatch(new
        {
            type = "sendUserInput",
            serverId = SelectedServer.Config.Id,
            bufferName = SelectedBuffer.Name,
            input = text,
        });
        CommandInput = string.Empty;
    }

    public void TriggerMockBurst(uint count)
    {
        if (SelectedServer is null) return;
        string buf = SelectedBuffer?.Kind == "channel" ? SelectedBuffer.Name : "#relaypoint";
        _client.Dispatch(new
        {
            type = "triggerMockAction",
            serverId = SelectedServer.Config.Id,
            action = new { type = "burstMessages", buffer = buf, count },
        });
    }

    public void TriggerIrcv3Showcase()
    {
        if (SelectedServer is null) return;
        string buf = SelectedBuffer?.Kind == "channel" ? SelectedBuffer.Name : "#relaypoint";
        _client.Dispatch(new
        {
            type = "triggerMockAction",
            serverId = SelectedServer.Config.Id,
            action = new { type = "emitIrcv3Showcase", buffer = buf },
        });
    }

    private void ScheduleDrain()
    {
        if (_drainScheduled) return;
        _drainScheduled = true;
        _dispatcherQueue.TryEnqueue(() =>
        {
            _drainScheduled = false;
            var events = _client.DrainEvents(512);
            if (events.Count > 0)
            {
                // Full WinUI delta reducer mirrors RelaypointStore.swift.
                ReloadSnapshot();
                RefreshInspectorAndLogs();
            }
            if (events.Count == 512)
            {
                ScheduleDrain();
            }
        });
    }

    private void RefreshInspectorAndLogs()
    {
        if (SelectedServer is null) return;
        SelectedInspector = _client.GetServerInspector(SelectedServer.Config.Id);
        ActiveRawLog.Clear();
        foreach (var entry in _client.GetRawLog(SelectedServer.Config.Id, 500))
        {
            ActiveRawLog.Add(entry);
        }
    }

    private void SyncActiveBufferCollections()
    {
        ActiveMessages.Clear();
        ActiveMembers.Clear();
        if (SelectedBuffer is null) return;
        foreach (var msg in SelectedBuffer.Messages)
        {
            ActiveMessages.Add(msg);
        }
        foreach (var member in SelectedBuffer.Members)
        {
            ActiveMembers.Add(member);
        }
    }

    public event PropertyChangedEventHandler? PropertyChanged;
    private void OnPropertyChanged([CallerMemberName] string? name = null) =>
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));

    public void Dispose() => _client.Dispose();
}
