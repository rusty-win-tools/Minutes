using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace RustyPreview;

public sealed partial class MainWindow
{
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
                    progressLabel.Text = $"Analyzing turn {done + 1} of {total}…";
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
        var prompt = new ContentDialog
        {
            XamlRoot = Root.XamlRoot, RequestedTheme = Root.RequestedTheme, Title = "Follow-up recipient", Content = Layout(-1, filter, list),
            PrimaryButtonText = "Use speaker", SecondaryButtonText = "Unassign", CloseButtonText = "Cancel"
        };
        void Filter()
        {
            list.ItemsSource = names.Where(s => s.Contains(filter.Text, StringComparison.OrdinalIgnoreCase)).ToArray();
            list.SelectedIndex = list.Items.Count > 0 ? 0 : -1;
            prompt.IsPrimaryButtonEnabled = list.SelectedIndex >= 0;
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
        var indicator = Caption("");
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
                indicator.Text = $"{page + 1} / {pages}";
                FillList(list, rows, null);
            }
            finally { fetching = false; }
        }
        await LoadAsync(0);
        var nav = Row(ActionButton("Back", () => LoadAsync(page - 1)), indicator, ActionButton("More", () => LoadAsync(page + 1)));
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
