using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Input;
using Relaypoint.App.ViewModels;
using Windows.System;

namespace Relaypoint.App;

public sealed partial class MainWindow : Window
{
    public MainViewModel ViewModel { get; }

    public MainWindow()
    {
        InitializeComponent();
        ViewModel = new MainViewModel(DispatcherQueue);
        Closed += (_, _) => ViewModel.Dispose();
    }

    private void OnCommandInputKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter)
        {
            ViewModel.SendInput();
            e.Handled = true;
        }
    }

    private void OnSendClick(object sender, RoutedEventArgs e) => ViewModel.SendInput();
    private void OnBurst500Click(object sender, RoutedEventArgs e) => ViewModel.TriggerMockBurst(500);
    private void OnShowcaseClick(object sender, RoutedEventArgs e) => ViewModel.TriggerIrcv3Showcase();
}
