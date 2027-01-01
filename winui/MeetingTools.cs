using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private sealed class DetailPane
    {
        private readonly Border content = new() { Visibility = Visibility.Collapsed };
        private readonly Border empty = new();

        internal Grid Host(FrameworkElement view)
        {
            content.Child = view;
            return new Grid { Children = { content, empty } };
        }

        internal void Show()
        {
            empty.Visibility = Visibility.Collapsed;
            content.Visibility = Visibility.Visible;
        }

        internal void Explain(string glyph, string message, string help)
        {
            var prompt = RustyUi.Empty(glyph, message, help);
            prompt.Style = StyleFor("Inset");
            empty.Child = prompt;
            empty.Visibility = Visibility.Visible;
            content.Visibility = Visibility.Collapsed;
        }
    }

    private sealed class ListPager(string label)
    {
        private readonly Button back = IconButton("\uE76B", $"Previous page of {label}");
        private readonly Button next = IconButton("\uE76C", $"Next page of {label}");
        private readonly TextBlock indicator = Caption("");

        internal Grid Build(Func<int, Task> move)
        {
            indicator.VerticalAlignment = VerticalAlignment.Center;
            indicator.TextAlignment = TextAlignment.Center;
            back.IsEnabled = next.IsEnabled = false;
            back.Click += async (_, _) => await move(-1);
            next.Click += async (_, _) => await move(1);
            return Row(back, indicator, next);
        }

        internal void Update(JsonElement result)
        {
            int page = result.GetProperty("page").GetInt32();
            int pages = result.GetProperty("pages").GetInt32();
            int total = result.GetProperty("total").GetInt32();
            back.IsEnabled = page > 0;
            next.IsEnabled = page + 1 < pages;
            indicator.Text = pages > 1 ? $"{page + 1:N0} / {pages:N0}  ·  {total:N0}" : $"{total:N0} {(total == 1 ? "result" : "results")}";
            string info = $"Page {page + 1:N0} of {pages:N0}, {total:N0} matching {label}";
            AutomationProperties.SetName(indicator, info);
            ToolTipService.SetToolTip(indicator, info);
        }
    }

    private static ScrollViewer Split(FrameworkElement index, FrameworkElement detail, double minimumHeight,
        FrameworkElement? extra = null)
    {
        const double split = 670;
        var list = Card(index);
        list.Padding = new Thickness(12);
        var sheet = Card(detail);
        var page = new ScrollViewer { Content = RustyUi.Pair(list, sheet, split, .62) };
        void Fit()
        {
            double extraHeight = extra?.Visibility == Visibility.Visible ? extra.ActualHeight : 0;
            sheet.Height = Math.Max(page.ActualHeight, minimumHeight + extraHeight);
            list.Height = page.ActualWidth < split ? 275 : sheet.Height;
        }
        page.SizeChanged += (_, _) => Fit();
        if (extra != null)
        {
            extra.SizeChanged += (_, _) => Fit();
            extra.RegisterPropertyChangedCallback(UIElement.VisibilityProperty, (_, _) => Fit());
        }
        return page;
    }

    private Task OpenInputsAsync(string[] paths) => busy
        ? throw new InvalidOperationException("Finish or cancel the current operation before opening another meeting.")
        : RunAsync(() => LoadAsync(true, paths));

    private void EnableFileDrop()
    {
        Root.AllowDrop = true;
        Root.DragOver += (_, e) =>
        {
            if (!e.DataView.Contains(StandardDataFormats.StorageItems)) return;
            e.Handled = true;
            e.AcceptedOperation = busy || hostDialog || hostCheckingClose ? DataPackageOperation.None : DataPackageOperation.Copy;
            e.DragUIOverride.Caption = "Open one transcript or Minutes workspace";
        };
        Root.Drop += async (_, e) =>
        {
            if (!e.DataView.Contains(StandardDataFormats.StorageItems)) return;
            e.Handled = true;
            if (busy || hostDialog || hostCheckingClose) return;
            var deferral = e.GetDeferral();
            string[]? paths = null;
            try { await GuardAsync(async () => paths = (await e.DataView.GetStorageItemsAsync()).Select(f => f.Path).ToArray()); }
            finally { deferral.Complete(); }
            if (paths != null) await GuardAsync(async () =>
            {
                if (paths.Length != 1) throw new InvalidOperationException("Drop one transcript or workspace at a time.");
                if (await ConfirmAsync("Open this meeting?", paths[0] + "\nThe file is read locally. Nothing is sent or automatically saved.", "Open"))
                    await OpenInputsAsync(paths);
            });
        };
    }

    private async Task<JsonElement> AnalyzeAsync(object request)
    {
        cancelAnalysis = false;
        progressPanel.Visibility = Visibility.Visible;
        progress.IsIndeterminate = true;
        progressLabel.Text = "Reading meeting…";
        try
        {
            var result = await CallAsync(request);
            while (result.TryGetProperty("running", out _))
            {
                int total = result.GetProperty("total").GetInt32();
                if (total > 0 && !cancelAnalysis)
                {
                    int done = result.GetProperty("done").GetInt32();
                    progress.IsIndeterminate = false;
                    progress.Value = 100.0 * done / total;
                    progressLabel.Text = $"Analyzing turn {Math.Min(done + 1, total):N0} of {total:N0}…";
                }
                await Task.Delay(100);
                result = await CallAsync(new { op = "progress", cancel = cancelAnalysis });
            }
            return result;
        }
        finally { progressPanel.Visibility = Visibility.Collapsed; }
    }

    private async Task CopyTurnAsync()
    {
        if (turnId == null) throw new InvalidOperationException("Choose a dialogue turn.");
        if (!await ConfirmAsync("Copy the original dialogue?", "Includes the source path or pasted-text label, speaker and available timestamps. Clipboard history may retain a copy.", "Copy")) return;
        var info = await CallAsync(new { op = "overview" });
        var data = new DataPackage();
        data.SetText($"{info.GetProperty("source")} · {turnLabel.Text}\n{original.Text}");
        Clipboard.SetContent(data);
        Notify("Copied the cited dialogue.", InfoBarSeverity.Success);
    }

    private async Task ViewSourceAsync()
    {
        if (sourceTurn is not int id) throw new InvalidOperationException("Select a review item first.");
        search.Text = "";
        ShowInput(false);
        GoTo(0);
        await TurnsAsync(0, id);
    }

    private async Task SpeakerAsync()
    {
        if (itemId == null) throw new InvalidOperationException("Choose a review item.");
        var rows = await CallAsync(new { op = "speakers" });
        var names = rows.EnumerateArray().Select(v => v.ToString()).ToArray();
        if (names.Length == 0) { Notify("No speaker labels were recognized. Enter a name in Owner."); return; }
        var filter = new TextBox { PlaceholderText = "Find a speaker" };
        AutomationProperties.SetName(filter, "Find a speaker");
        var list = List("Speakers from this transcript");
        list.MaxHeight = 220;
        var message = Hint("");
        var prompt = new ContentDialog
        {
            XamlRoot = Root.XamlRoot, RequestedTheme = Root.RequestedTheme, Title = "Follow-up recipient",
            Content = new StackPanel { Spacing = 8, Children = { filter, list, message } },
            PrimaryButtonText = "Use speaker", SecondaryButtonText = "Unassign", CloseButtonText = "Cancel"
        };
        void Filter()
        {
            list.ItemsSource = names.Where(s => s.Contains(filter.Text, StringComparison.OrdinalIgnoreCase)).ToArray();
            list.SelectedIndex = list.Items.Count > 0 ? 0 : -1;
            prompt.IsPrimaryButtonEnabled = list.SelectedIndex >= 0;
            message.Text = list.Items.Count == 0 ? "No matching speakers. Try a different name or type one in Owner." :
                "Check the speaker’s name before assigning a follow-up.";
        }
        filter.TextChanging += (_, _) => Filter();
        Filter();
        ContentDialogResult answer;
        hostDialog = true;
        try { answer = await prompt.ShowAsync(); }
        finally { hostDialog = false; }
        if (answer == ContentDialogResult.Primary && list.SelectedItem is string selected) owner.Text = selected;
        else if (answer == ContentDialogResult.Secondary) owner.Text = "";
    }

    private async Task LinksAsync()
    {
        if (recipient == null) throw new InvalidOperationException("Choose a recipient first.");
        var list = List("Included items in this follow-up");
        list.Height = 260;
        var pager = new ListPager("linked review items");
        int page = 0, pages = 1;
        bool fetching = false;
        async Task LoadAsync(int target)
        {
            if (fetching || target < 0 || target >= pages) return;
            fetching = true;
            try
            {
                var rows = await CallAsync(new { op = "draftItems", key = recipient, page = target });
                page = rows.GetProperty("page").GetInt32();
                pages = rows.GetProperty("pages").GetInt32();
                pager.Update(rows);
                FillList(list, rows, null);
            }
            finally { fetching = false; }
        }
        var nav = pager.Build(step => GuardAsync(() => LoadAsync(page + step)));
        await LoadAsync(0);
        var prompt = new ContentDialog
        {
            XamlRoot = Root.XamlRoot, RequestedTheme = Root.RequestedTheme, Title = "Linked review items", Content = Layout(-1, list, nav),
            PrimaryButtonText = "Review item", CloseButtonText = "Cancel"
        };
        hostDialog = true;
        ContentDialogResult answer;
        try { answer = await prompt.ShowAsync(); }
        finally { hostDialog = false; }
        if (!fetching && answer == ContentDialogResult.Primary && list.SelectedItem is ListViewItem { Tag: int id }) Jump(id);
    }

    private async Task HistoryAsync()
    {
        var history = await CallAsync(new { op = "history" });
        if (history.GetProperty("label").GetString() is not string label)
            throw new InvalidOperationException("No workspace change yet. Undo typing directly in the text field.");
        bool redo = history.GetProperty("redo").GetBoolean();
        string verb = redo ? "Redo" : "Undo";
        if (!await ConfirmAsync($"{verb} the last change?", $"Change to {label}. This affects only the open workspace. Check linked follow-ups again.", verb)) return;
        var info = await CallAsync(new { op = redo ? "redo" : "undo", confirmed = true });
        dirty = true;
        binding = true;
        try { title.Text = info.GetProperty("name").ToString(); }
        finally { binding = false; }
        ShowOverview(info);
        await TurnsAsync(turnPage, turnId);
        if (hostIndex == 1) await ItemsAsync(reviewPage);
        if (hostIndex == 2) await DraftsAsync();
        Notify($"{verb} complete. Save a workspace to keep this version.");
    }
}
