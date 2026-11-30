using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace PolyDesktop;

public partial class App : Application
{
    private Window window;
    public App() => InitializeComponent();

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        int count = Native.poly_initial(0);
        var label = new TextBlock { Text = count.ToString(), FontSize = 32 };
        var button = new Button { Content = "Increment" };
        button.Click += (_, _) => {
            count = Native.poly_increment(count);
            label.Text = count.ToString();
        };
        var panel = new StackPanel { Spacing = 12, Padding = new Thickness(32) };
        panel.Children.Add(label);
        panel.Children.Add(button);
        window = new Window { Title = "Counter", Content = panel };
        window.Activate();
    }
}
