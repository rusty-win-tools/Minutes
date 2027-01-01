using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private readonly TextBox paste = Editor("Paste a transcript, captions or speaker dialogue…");
    private readonly TextBox title = new() { PlaceholderText = "Meeting name", FontSize = 18 };
    private readonly TextBox search = new() { PlaceholderText = "Speaker, timestamp or phrase" };
    private readonly TextBlock sourceInfo = Caption("");
    private readonly TextBlock saveStatus = Caption("");
    private readonly ListPager turnPager = new("dialogue turns");
    private readonly DetailPane turnPane = new();
    private readonly TextBlock turnLabel = Heading("Choose a turn");
    private readonly TextBlock original = Paragraph("");
    private readonly ListView turns = List("Dialogue turns");
    private readonly ComboBox links = Choice("Linked suggestions");
    private readonly Button openLinked = new() { Content = "Review" };
    private readonly ComboBox manualKind = Choice("Manual item type", "Decision", "Action", "Open question", "Date mention");
    private readonly ListView suggestions = List("Review items");
    private readonly ComboBox states = Choice("Review state", "Pending", "Included", "Dismissed", "All states");
    private readonly ComboBox types = Choice("Item type", "All types", "Decision", "Action", "Open question", "Date mention");
    private readonly ComboBox kind = Choice("Type", "Decision", "Action", "Open question", "Date mention");
    private readonly TextBox wording = Editor("Review wording");
    private readonly TextBox owner = new() { PlaceholderText = "Owner (optional)" };
    private readonly TextBox due = new() { PlaceholderText = "Date wording" };
    private readonly ListPager reviewPager = new("review items");
    private readonly DetailPane reviewPane = new();
    private readonly TextBlock citation = Caption("");
    private readonly TextBlock quote = Paragraph("");
    private readonly TextBlock why = Paragraph("");
    private readonly TextBlock evidence = Paragraph("");
    private readonly ListView people = List("Follow-up recipients");
    private readonly TextBox draft = Editor("Include an item with an owner to prepare their follow-up.");
    private readonly TextBlock draftInfo = Hint("");
    private readonly TextBlock ownerWarning = Hint("");
    private readonly DetailPane draftPane = new();
    private readonly Panel draftActions = RustyUi.Toolbar();
    private readonly Button draftLinks = new() { Content = "Linked review items" };
    private readonly TextBlock generated = Paragraph("");
    private readonly StackPanel conflict = new() { Spacing = 6 };
    private readonly TextBox minutes = Editor("Include at least one item in Review to preview the minutes.");
    private readonly CheckBox excerpts = new() { Content = "Include source excerpts", IsChecked = true };
    private readonly TextBlock outputInfo = Hint("");
    private readonly DetailPane minutesPane = new();
    private readonly Panel outputActions = RustyUi.Toolbar();
    private readonly Grid transcript = new();
    private readonly Grid input = new();
    private readonly Grid workspace = new() { Visibility = Visibility.Collapsed };
    private readonly ProgressBar progress = new();
    private readonly TextBlock progressLabel = Caption("");
    private readonly StackPanel progressPanel = new() { Spacing = 6, Visibility = Visibility.Collapsed };
    private readonly Button returnToMeeting = new() { Content = "Return to meeting" };
    private readonly List<Button> meetingCommands = [];
    private static readonly string[] Kinds = ["Decision", "Action", "Question", "Date"];
    private bool busy, binding, loaded, dirty, titleChanged, reviewChanged, draftChanged, stale, cancelAnalysis;
    private int turnPage, reviewPage, turnPages, reviewPages;
    private int pendingPage = -1;
    private int? turnId, itemId, reveal, sourceTurn;
    private string? recipient;

    private static TextBox Editor(string placeholder)
    {
        var box = new TextBox
        {
            PlaceholderText = placeholder, AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, FontSize = 16,
            VerticalAlignment = VerticalAlignment.Stretch, VerticalContentAlignment = VerticalAlignment.Top, Padding = new Thickness(12)
        };
        ScrollViewer.SetVerticalScrollBarVisibility(box, ScrollBarVisibility.Auto);
        return box;
    }

    private static TextBlock Paragraph(string text) => new() { Text = text, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };

    private static TextBlock Hint(string text)
    {
        var hint = Caption(text);
        hint.TextWrapping = TextWrapping.Wrap;
        hint.TextTrimming = TextTrimming.None;
        return hint;
    }

    private static ListView List(string label)
    {
        var list = new ListView { IsItemClickEnabled = true, ItemContainerStyle = StyleFor("ResultItem") };
        AutomationProperties.SetName(list, label);
        return list;
    }

    private static ComboBox Choice(string name, params string[] options)
    {
        var picker = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch, MinWidth = 0, PlaceholderText = name };
        AutomationProperties.SetName(picker, name);
        foreach (string value in options) picker.Items.Add(value);
        if (options.Length > 0) picker.SelectedIndex = 0;
        return picker;
    }

    private static Grid Layout(int fill, params FrameworkElement[] items)
    {
        var grid = new Grid { RowSpacing = 9 };
        for (int i = 0; i < items.Length; i++)
        {
            grid.RowDefinitions.Add(new RowDefinition { Height = i == fill ? new GridLength(1, GridUnitType.Star) : GridLength.Auto });
            Grid.SetRow(items[i], i);
            grid.Children.Add(items[i]);
        }
        return grid;
    }

    private static Grid WithAction(FrameworkElement field, FrameworkElement action)
    {
        var grid = new Grid { ColumnSpacing = 8 };
        grid.ColumnDefinitions.Add(new ColumnDefinition());
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        Grid.SetColumn(action, 1);
        grid.Children.Add(field);
        grid.Children.Add(action);
        return grid;
    }

    private Button Command(string label, Func<Task> run, bool primary = false) =>
        ActionButton(label, () => RunAsync(run), primary);

    private void BuildPages()
    {
        ReceivePathsAsync = OpenInputsAsync;
        EnableFileDrop();
        foreach (var (box, name) in new[] { (title, "Meeting name"), (search, "Find in transcript"), (paste, "Transcript"),
            (wording, "Wording for the minutes"), (owner, "Owner"), (due, "Date wording"), (draft, "Follow-up text"), (minutes, "Minutes preview") })
            AutomationProperties.SetName(box, name);
        returnToMeeting.Click += (_, _) => ShowInput(false);
        var analyze = Command("Analyze text", () => LoadAsync(false), true);
        ToolTipService.SetToolTip(analyze, "Analyze pasted dialogue (Ctrl+Enter)");
        input.Children.Add(Layout(1, RustyUi.Inset(new StackPanel { Spacing = 4, Children =
        {
            Heading("Paste dialogue or open a file"),
            Hint("Use speaker labels or timed captions. Open text, WebVTT or SRT, or resume a saved .minutes workspace.")
        } }), paste, RustyUi.Toolbar(analyze, returnToMeeting),
            Hint("Analysis runs offline. Review suggestions before including them. No transcript is saved automatically.")));
        sourceInfo.TextWrapping = TextWrapping.Wrap;
        sourceInfo.MaxLines = 2;
        saveStatus.VerticalAlignment = VerticalAlignment.Center;
        turnLabel.TextWrapping = TextWrapping.Wrap;
        turnLabel.MaxLines = 2;
        original.FontSize = 16;
        original.LineHeight = 24;
        manualKind.SelectedIndex = 1;
        var find = IconButton("\uE721", "Find in transcript (Enter)");
        find.Click += async (_, _) => await GuardAsync(() => RunAsync(() => TurnsAsync(0)));
        var dialogue = Layout(1, WithAction(search, find), turns,
            turnPager.Build(step => GuardAsync(() => RunAsync(() => TurnsAsync(turnPage + step)))));
        openLinked.Click += async (_, _) => await GuardAsync(() => RunAsync(OpenLinkedAsync));
        var source = Layout(2, WithAction(Heading("Original lines"), Command("Copy citation", CopyTurnAsync)), turnLabel,
            RustyUi.Inset(new ScrollViewer { Content = original }), WithAction(links, openLinked),
            WithAction(manualKind, Command("Add for review", ManualAsync, true)));
        workspace.Children.Add(Layout(2, WithAction(title, saveStatus), sourceInfo, Split(dialogue, turnPane.Host(source), 350)));
        transcript.Children.Add(input);
        transcript.Children.Add(workspace);
        progressLabel.VerticalAlignment = VerticalAlignment.Center;
        progressPanel.Children.Add(WithAction(progressLabel, ActionButton("Cancel analysis", () =>
        {
            cancelAnalysis = true;
            progressLabel.Text = "Cancelling…";
            return Task.CompletedTask;
        })));
        progressPanel.Children.Add(progress);
        AutomationProperties.SetName(progress, "Transcript analysis");
        Button MeetingCommand(string label, Func<Task> action)
        {
            var command = Command(label, action);
            meetingCommands.Add(command);
            return command;
        }
        Button Save() => MeetingCommand("Save workspace", SaveAsync);
        Button History() => MeetingCommand("Undo / redo", HistoryAsync);
        AddPage("Transcript", "\uE8A5", Layout(1, progressPanel, transcript),
            () => !busy && turnId is int id ? RunAsync(() => TurnAsync(id)) : Task.CompletedTask, RustyUi.Toolbar(
            ActionButton("Paste", () => { ShowInput(true); paste.Focus(FocusState.Keyboard); return Task.CompletedTask; }),
            Command("Open", () => LoadAsync(true)), History(), Save()));

        var list = Layout(1, RustyUi.Pair(states, types, 268, .85), suggestions,
            reviewPager.Build(step => GuardAsync(() => RunAsync(() => ItemsAsync(reviewPage + step)))));
        var sourceLines = new Expander
        {
            Header = "Recognition cue and original lines", HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            Content = new ScrollViewer { MaxHeight = 150, Content = Layout(-1, why, RustyUi.Inset(evidence)) }
        };
        Button Decision(string label, string state, bool primary = false) =>
            ActionButton(label, () => RunAsync(() => ReviewAsync(state), flushReview: false), primary);
        var speakers = Command("…", SpeakerAsync);
        AutomationProperties.SetName(speakers, "Choose a speaker as owner");
        ToolTipService.SetToolTip(speakers, "Choose a speaker as owner");
        citation.VerticalAlignment = VerticalAlignment.Center;
        citation.TextWrapping = TextWrapping.Wrap;
        citation.MaxLines = 2;
        quote.FontSize = 15;
        var fields = RustyUi.Pair(kind, RustyUi.Cells((WithAction(owner, speakers), 1.45), (due, 1)), 490, .48);
        var include = Decision("Include & next", "Included", true);
        ToolTipService.SetToolTip(include, "Include this item in the minutes (Ctrl+Enter)");
        var edit = Layout(4, WithAction(citation, Command("View source", ViewSourceAsync)),
            RustyUi.Inset(new ScrollViewer { MaxHeight = 72, Content = quote }), sourceLines, fields, wording,
            RustyUi.Toolbar(include, Decision("Dismiss", "Dismissed"), Decision("Reopen", "Pending")));
        AddPage("Review", "\uE73A", Split(list, reviewPane.Host(edit), 395, sourceLines),
            () => RefreshAsync(() => ItemsAsync(reviewPage)), RustyUi.Toolbar(History(), Save()));

        conflict.Children.Add(RustyUi.Inset(new StackPanel { Spacing = 8, Children =
        {
            Heading("Included items changed"), Hint("Compare this new suggestion with your edited draft before copying or exporting."),
            new ScrollViewer { Content = generated, MaxHeight = 120 },
            RustyUi.Toolbar(Command("Keep my edited draft", () => ResolveAsync("keep"), true),
                Command("Reset to suggestion", () => ResolveAsync("reset")))
        } }));
        conflict.Visibility = Visibility.Collapsed;
        draftActions.Children.Add(Command("Reset", () => ResolveAsync("reset")));
        draftActions.Children.Add(Command("Copy", () => OutputAsync(true, false)));
        draftActions.Children.Add(Command("Export text", () => OutputAsync(true, true)));
        var follow = Layout(2, draftInfo, conflict, draft, draftActions);
        draftLinks.Click += async (_, _) => await GuardAsync(() => RunAsync(LinksAsync));
        var recipients = RustyUi.Cells((Heading("Recipients"), 3), (RustyUi.Cell("Items", true, true), 1));
        recipients.Padding = new Thickness(12, 0, 14, 0);
        AddPage("Follow-ups", "\uE715", Split(Layout(1, recipients, people, ownerWarning,
            draftLinks, Hint("Drafts only. Nothing is sent.")), draftPane.Host(follow), 310, conflict),
            () => RefreshAsync(DraftsAsync), RustyUi.Toolbar(History(), Save()));
        minutes.IsReadOnly = true;
        outputActions.Children.Add(Command("Copy", () => OutputAsync(false, false)));
        outputActions.Children.Add(Command("Export text", () => OutputAsync(false, true), true));
        outputActions.Visibility = Visibility.Collapsed;
        outputInfo.VerticalAlignment = VerticalAlignment.Center;
        AddPage("Minutes", "\uE8A9", Layout(1, RustyUi.Pair(outputInfo, excerpts, 520, 1.45), minutesPane.Host(minutes),
            Hint("The export includes the source path or pasted-text label. It does not save your workspace.")),
            () => RefreshAsync(PreviewAsync), RustyUi.Toolbar(outputActions, Save()));

        turns.ItemClick += async (_, e) =>
        {
            if (e.ClickedItem is ListViewItem { Tag: int id }) await GuardAsync(() => RunAsync(() => TurnAsync(id)));
        };
        suggestions.ItemClick += async (_, e) =>
        {
            if (e.ClickedItem is ListViewItem { Tag: int id }) await GuardAsync(() => RunAsync(() => ItemAsync(id)));
        };
        people.ItemClick += async (_, e) =>
        {
            if (e.ClickedItem is ListViewItem { Tag: string key }) await GuardAsync(() => RunAsync(() => DraftAsync(key)));
        };
        paste.TextChanging += (_, _) => Status();
        title.TextChanging += (_, _) => { if (!binding && loaded) { titleChanged = dirty = true; Status(); } };
        void MarkReview()
        {
            if (binding || itemId == null) return;
            reviewChanged = dirty = true;
            Status();
            citation.Text = $"Edited · pending review  ·  {citation.Tag}";
        }
        kind.SelectionChanged += (_, _) => MarkReview();
        foreach (var box in new[] { wording, owner, due }) box.TextChanging += (_, _) => MarkReview();
        draft.TextChanging += (_, _) => { if (!binding && recipient != null) { draftChanged = dirty = true; Status(); } };
        foreach (var picker in new[] { states, types })
            picker.SelectionChanged += async (_, _) =>
            {
                if (!binding && loaded) await GuardAsync(() => RunAsync(() => ItemsAsync(0)));
            };
        excerpts.Checked += async (_, _) => await GuardAsync(() => RunAsync(PreviewAsync));
        excerpts.Unchecked += async (_, _) => await GuardAsync(() => RunAsync(PreviewAsync));
        search.KeyDown += async (_, e) =>
        {
            if (e.Key != VirtualKey.Enter) return;
            e.Handled = true;
            await GuardAsync(() => RunAsync(() => TurnsAsync(0)));
        };
        void Shortcut(VirtualKey key, Func<Task> action)
        {
            var shortcut = new KeyboardAccelerator { Key = key, Modifiers = VirtualKeyModifiers.Control };
            shortcut.Invoked += async (_, e) =>
            {
                if (busy || hostDialog || hostCheckingClose) return;
                if (key == VirtualKey.Enter && hostIndex != 1 && (hostIndex != 0 || input.Visibility != Visibility.Visible)) return;
                e.Handled = true;
                await GuardAsync(() => RunAsync(action, flushReview: key != VirtualKey.Enter || hostIndex != 1));
            };
            Root.KeyboardAccelerators.Add(shortcut);
        }
        Shortcut(VirtualKey.O, () => LoadAsync(true));
        Shortcut(VirtualKey.S, SaveAsync);
        Shortcut(VirtualKey.Enter, () => hostIndex == 1 ? ReviewAsync("Included") : LoadAsync(false));
        Shortcut(VirtualKey.F, () =>
        {
            GoTo(0);
            ShowInput(!loaded);
            if (loaded) { search.Focus(FocusState.Keyboard); search.SelectAll(); }
            else paste.Focus(FocusState.Keyboard);
            return Task.CompletedTask;
        });
        Shortcut(VirtualKey.E, () => { GoTo(3); return Task.CompletedTask; });
        CanClosePreviewAsync = async () =>
        {
            if (busy || !await CanDiscardPasteAsync()) return false;
            bool close = false;
            await RunAsync(async () => close = await CanLeaveAsync());
            return close;
        };
        SetEditable();
        Status();
    }

    private void Status()
    {
        Title = $"{(dirty || paste.Text.Length > 0 ? "*" : "")}{(loaded ? title.Text : "Meeting")} — Rusty Minutes";
        saveStatus.Text = dirty ? "Unsaved changes" : paste.Text.Length > 0 ? "Paste not saved" : "Workspace saved";
    }

    private void ShowInput(bool show)
    {
        input.Visibility = ShowIf(show);
        workspace.Visibility = ShowIf(!show);
    }

    private void SetEditable()
    {
        title.IsReadOnly = paste.IsReadOnly = busy;
        owner.IsReadOnly = wording.IsReadOnly = due.IsReadOnly = busy || itemId == null;
        kind.IsEnabled = !busy && itemId != null;
        states.IsEnabled = types.IsEnabled = excerpts.IsEnabled = loaded && !busy;
        links.IsEnabled = openLinked.IsEnabled = !busy && links.Items.Count > 0;
        draftLinks.IsEnabled = !busy && recipient != null;
        returnToMeeting.Visibility = ShowIf(loaded);
        returnToMeeting.IsEnabled = !busy;
        foreach (var command in meetingCommands) command.Visibility = ShowIf(loaded);
        draft.IsReadOnly = busy || recipient == null;
        turns.IsEnabled = suggestions.IsEnabled = people.IsEnabled = !busy;
    }

    private Task RefreshAsync(Func<Task> refresh)
    {
        if (!busy) return RunAsync(refresh);
        pendingPage = hostIndex;
        return Task.CompletedTask;
    }

    private async Task RunAsync(Func<Task> action, bool flushReview = true)
    {
        if (busy || hostDialog) return;
        busy = true;
        SetEditable();
        try
        {
            if (reviewChanged && flushReview) await UpdateItemAsync("Pending");
            if (draftChanged)
            {
                await CallAsync(new { op = "editDraft", key = recipient, text = draft.Text });
                draftChanged = false;
            }
            if (titleChanged)
            {
                await CallAsync(new { op = "title", title = title.Text });
                titleChanged = false;
            }
            await action();
        }
        finally
        {
            busy = false;
            SetEditable();
            Status();
            int page = pendingPage;
            pendingPage = -1;
            if (page >= 0 && page == hostIndex)
                DispatcherQueue.TryEnqueue(() => { if (!hostClosing && hostIndex == page) GoTo(page); });
        }
    }

    private Task<bool> CanDiscardPasteAsync() => paste.Text.Length == 0 ? Task.FromResult(true)
        : ConfirmAsync("Discard unanalyzed text?", "This pasted transcript is not part of the workspace.", "Discard");

    private async Task<bool> CanLeaveAsync()
    {
        if (!dirty) return true;
        var dialog = new ContentDialog
        {
            XamlRoot = Root.XamlRoot, RequestedTheme = Root.RequestedTheme, Title = "Save the meeting workspace?",
            Content = "A new, unencrypted .minutes file keeps the full transcript, reviews and draft edits. Text exports do not.",
            PrimaryButtonText = "Save", SecondaryButtonText = "Discard", CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Primary
        };
        hostDialog = true;
        ContentDialogResult choice;
        try { choice = await dialog.ShowAsync(); }
        finally { hostDialog = false; }
        if (choice == ContentDialogResult.Primary) await SaveAsync();
        return !dirty || choice == ContentDialogResult.Secondary;
    }

    private async Task LoadAsync(bool open, string[]? paths = null)
    {
        if (open)
        {
            if (paths == null)
            {
                string? path = await OpenFileAsync(".txt", ".text", ".md", ".transcript", ".vtt", ".srt", ".minutes");
                if (path == null) return;
                paths = [path];
            }
            if (paths.Length != 1 || !LocalInputPaths(paths))
                throw new InvalidOperationException("Open one transcript or workspace on a local drive.");
            if (!await CanDiscardPasteAsync()) return;
        }
        if (!await CanLeaveAsync()) return;
        GoTo(0);
        var result = await AnalyzeAsync(new { op = open ? "open" : "analyze", paths, text = open ? null : paste.Text,
            discard = true, background = true });
        if (result.TryGetProperty("cancelled", out _))
        {
            Notify("Cancelled. Your previous meeting and pasted text are unchanged.");
            return;
        }
        var info = result.GetProperty("info");
        binding = true;
        try
        {
            loaded = true;
            dirty = result.GetProperty("dirty").GetBoolean();
            turnPage = reviewPage = 0;
            turnId = itemId = reveal = sourceTurn = null;
            recipient = null;
            states.SelectedIndex = types.SelectedIndex = 0;
            title.Text = info.GetProperty("name").ToString();
            paste.Text = search.Text = wording.Text = owner.Text = due.Text = draft.Text = minutes.Text = "";
            ShowOverview(info);
        }
        finally { binding = false; }
        ShowInput(false);
        GoTo(0);
        await TurnsAsync(0);
        Notify($"{info.GetProperty("pending")} suggestions pending. Verify the original wording in Review.");
    }

    private async Task<string?> NewFileAsync(string name, string extension)
    {
        var picker = new Microsoft.Windows.Storage.Pickers.FileSavePicker(AppWindow.Id) { SuggestedFileName = name, DefaultFileExtension = extension };
        picker.FileTypeChoices.Add("New file", new List<string> { extension });
        var path = (await picker.PickSaveFileAsync())?.Path;
        if (path != null && !LocalInputPaths([path])) throw new InvalidOperationException("Choose a local file.");
        return path;
    }

    private async Task SaveAsync()
    {
        if (!loaded) throw new InvalidOperationException("Analyze or open a meeting first.");
        if (await NewFileAsync("Meeting workspace", ".minutes") is not string path) return;
        await CallAsync(new { op = "workspace", path });
        dirty = false;
        Notify("Workspace saved. Keep the unencrypted transcript in a trusted location.", InfoBarSeverity.Success);
    }

    private static int? FillList(ListView list, JsonElement result, int? preferred)
    {
        list.Items.Clear();
        foreach (var row in result.GetProperty("rows").EnumerateArray())
        {
            int id = row.GetProperty("id").GetInt32();
            var label = RustyUi.Cell(row.GetProperty("label").ToString(), muted: true);
            var summary = RustyUi.Cell(row.GetProperty("summary").ToString());
            summary.TextWrapping = TextWrapping.Wrap;
            summary.MaxLines = 3;
            var item = new ListViewItem { Tag = id, Content = new StackPanel { Spacing = 4, Children = { label, summary } } };
            AutomationProperties.SetName(item, $"{label.Text}: {summary.Text}");
            list.Items.Add(item);
            if (preferred == id) list.SelectedItem = item;
        }
        if (list.SelectedIndex == -1 && list.Items.Count > 0) list.SelectedIndex = 0;
        if (list.SelectedItem is not ListViewItem selected) return null;
        list.ScrollIntoView(selected);
        return (int)selected.Tag;
    }

    private void ShowOverview(JsonElement info)
    {
        var skipped = info.GetProperty("skipped");
        string lines = string.Join(", ", skipped.EnumerateArray().Take(12).Select(line => line.ToString()));
        string warning = lines == "" ? "" : $"  ·  {skipped.GetArrayLength()} skipped caption blocks at lines {lines}" +
            (skipped.GetArrayLength() > 12 ? "…" : "");
        sourceInfo.Text = $"{info.GetProperty("turns")} turns  ·  {info.GetProperty("total")} items{warning}  ·  {info.GetProperty("source")}";
        ToolTipService.SetToolTip(sourceInfo, sourceInfo.Text);
    }

    private async Task TurnsAsync(int page, int? preferred = null)
    {
        if (page < 0 || (page != 0 && page >= turnPages)) return;
        var result = await CallAsync(new { op = "turns", page, query = search.Text, select = preferred });
        turnPage = result.GetProperty("page").GetInt32();
        turnPages = result.GetProperty("pages").GetInt32();
        turnPager.Update(result);
        turnId = FillList(turns, result, preferred);
        if (turnId is int id) await TurnAsync(id);
        else
        {
            original.Text = "";
            links.Items.Clear();
            turnPane.Explain("\uE721", "No matching dialogue", "Search for a different speaker or phrase, or clear the search and press Enter.");
        }
    }

    private async Task TurnAsync(int id)
    {
        var turn = await CallAsync(new { op = "turn", id });
        turnId = id;
        turnPane.Show();
        turnLabel.Text = turn.GetProperty("label").ToString();
        ToolTipService.SetToolTip(turnLabel, turnLabel.Text);
        original.Text = turn.GetProperty("original").ToString();
        links.Items.Clear();
        foreach (var row in turn.GetProperty("linked").EnumerateArray())
            links.Items.Add(new ComboBoxItem { Tag = row.GetProperty("id").GetInt32(), Content = $"{row.GetProperty("kind")} · {row.GetProperty("state")}" });
        links.PlaceholderText = links.Items.Count == 0 ? "No linked suggestions" : "Linked suggestions";
        if (links.Items.Count != 0) links.SelectedIndex = 0;
    }

    private void Jump(int id)
    {
        binding = true;
        states.SelectedIndex = 3;
        types.SelectedIndex = 0;
        binding = false;
        reveal = id;
        DispatcherQueue.TryEnqueue(() => GoTo(1));
    }

    private Task OpenLinkedAsync()
    {
        if (links.SelectedItem is not ComboBoxItem { Tag: int id }) throw new InvalidOperationException("Select a linked suggestion.");
        Jump(id);
        return Task.CompletedTask;
    }

    private async Task ManualAsync()
    {
        var result = await CallAsync(new { op = "manual", id = turnId, kind = Kinds[manualKind.SelectedIndex] });
        dirty = true;
        ShowOverview(await CallAsync(new { op = "overview" }));
        Jump(result.GetProperty("id").GetInt32());
    }

    private async Task ItemsAsync(int page, int? after = null)
    {
        if (!loaded)
        {
            reviewPane.Explain("\uE8A5", "No meeting open", "Analyze dialogue or open a workspace in Transcript to start reviewing items.");
            return;
        }
        if (page < 0 || (page != 0 && page >= reviewPages && reveal == null)) return;
        var result = await CallAsync(new { op = "items", page, select = reveal, after,
            state = states.SelectedIndex == 3 ? null : states.SelectedItem as string,
            kind = types.SelectedIndex == 0 ? null : types.SelectedItem as string });
        reviewPage = result.GetProperty("page").GetInt32();
        reviewPages = result.GetProperty("pages").GetInt32();
        reviewPager.Update(result);
        int? selected = result.GetProperty("selected").ValueKind == JsonValueKind.Number ? result.GetProperty("selected").GetInt32() : null;
        itemId = FillList(suggestions, result, selected);
        reveal = null;
        if (itemId is int id) await ItemAsync(id);
        else
        {
            sourceTurn = null;
            reviewPane.Explain("\uE73A", "No matching items", "Try All states and All types, or choose Add for review on a turn in Transcript.");
            citation.Text = quote.Text = why.Text = evidence.Text = wording.Text = owner.Text = due.Text = "";
        }
    }

    private async Task ItemAsync(int id)
    {
        var result = await CallAsync(new { op = "item", id });
        var item = result.GetProperty("item");
        binding = true;
        try
        {
            itemId = id;
            reviewPane.Show();
            sourceTurn = item.GetProperty("turn").GetInt32();
            citation.Text = result.GetProperty("label").ToString();
            citation.Tag = citation.Text;
            ToolTipService.SetToolTip(citation, citation.Text);
            quote.Text = $"“{item.GetProperty("quote")}”";
            why.Text = item.GetProperty("why").ToString();
            evidence.Text = result.GetProperty("original").ToString();
            kind.SelectedIndex = Array.IndexOf(Kinds, item.GetProperty("kind").ToString());
            wording.Text = item.GetProperty("text").ToString();
            owner.Text = item.GetProperty("owner").ToString();
            due.Text = item.GetProperty("date").ToString();
        }
        finally { binding = false; }
    }

    private async Task UpdateItemAsync(string state)
    {
        if (itemId == null) throw new InvalidOperationException("Select a suggestion first.");
        await CallAsync(new { op = "review", id = itemId, state, kind = Kinds[kind.SelectedIndex],
            text = wording.Text, owner = owner.Text, date = due.Text });
        dirty = true;
        reviewChanged = false;
    }

    private async Task ReviewAsync(string state)
    {
        await UpdateItemAsync(state);
        if (state == "Pending") reveal = itemId;
        await ItemsAsync(reviewPage, state == "Pending" ? null : itemId);
    }

    private async Task DraftsAsync()
    {
        people.Items.Clear();
        if (!loaded)
        {
            draftPane.Explain("\uE715", "No meeting open", "Open a meeting in Transcript, then include items with an owner in Review.");
            return;
        }
        int unassigned = (await CallAsync(new { op = "overview" })).GetProperty("unassigned").GetInt32();
        ownerWarning.Text = unassigned == 1 ? "One action lacks an owner and appears only in the minutes." :
            $"{unassigned:N0} actions lack an owner and appear only in the minutes.";
        ownerWarning.Visibility = ShowIf(unassigned > 0);
        var result = await CallAsync(new { op = "drafts" });
        foreach (var person in result.EnumerateArray())
        {
            string key = person.GetProperty("key").ToString();
            string name = person.GetProperty("name").ToString();
            string state = person.GetProperty("stale").GetBoolean() ? "Needs review" :
                person.GetProperty("edited").GetBoolean() ? "Edited" : "Generated";
            int count = person.GetProperty("count").GetInt32();
            var recipientLabel = new StackPanel { Spacing = 3, Children = { RustyUi.Cell(name), Caption(state) } };
            var item = new ListViewItem
            {
                Tag = key, Content = RustyUi.Cells((recipientLabel, 3), (RustyUi.Cell($"{count:N0}", numeric: true), 1))
            };
            AutomationProperties.SetName(item, $"{name}, {count} items, {state}");
            people.Items.Add(item);
            if (key == recipient) people.SelectedItem = item;
        }
        if (people.SelectedIndex == -1 && people.Items.Count > 0) people.SelectedIndex = 0;
        if (people.SelectedItem is ListViewItem { Tag: string who }) await DraftAsync(who);
        else
        {
            recipient = null;
            stale = false;
            draft.Text = draftInfo.Text = "";
            conflict.Visibility = Visibility.Collapsed;
            draftPane.Explain("\uE715", "No follow-ups yet", "Assign an owner to an item and include it in Review. Each person gets a separate draft.");
        }
    }

    private async Task DraftAsync(string key)
    {
        var result = await CallAsync(new { op = "draft", key });
        binding = true;
        try
        {
            recipient = key;
            draftPane.Show();
            draftInfo.Text = $"To: {result.GetProperty("recipient")}  ·  Edit and verify before copying";
            draft.Text = result.GetProperty("text").ToString();
            generated.Text = result.GetProperty("generated").ToString();
            stale = result.GetProperty("stale").GetBoolean();
            conflict.Visibility = ShowIf(stale);
            draftActions.Visibility = ShowIf(!stale);
        }
        finally { binding = false; }
    }

    private async Task ResolveAsync(string op)
    {
        if (recipient == null) throw new InvalidOperationException("Choose a recipient.");
        if (!await ConfirmAsync(op == "keep" ? "Keep your edited draft?" : "Reset to the new suggestion?",
            op == "keep" ? "Use this text despite changes to reviewed items." : "This discards your edits to this person's draft.", "Continue")) return;
        await CallAsync(new { op, key = recipient, confirmed = true });
        dirty = true;
        await DraftsAsync();
    }

    private async Task PreviewAsync()
    {
        minutes.Text = "";
        outputActions.Visibility = Visibility.Collapsed;
        if (!loaded)
        {
            minutesPane.Explain("\uE8A5", "No meeting open", "Open a meeting or analyze pasted text in Transcript first.");
            return;
        }
        var info = await CallAsync(new { op = "overview" });
        int included = info.GetProperty("included").GetInt32();
        int pending = info.GetProperty("pending").GetInt32();
        int dismissed = info.GetProperty("total").GetInt32() - included - pending;
        outputInfo.Text = $"{included:N0} included  ·  {pending:N0} pending  ·  {dismissed:N0} dismissed";
        if (included == 0)
        {
            minutesPane.Explain("\uE73A", "Nothing included yet", "Choose Include & next in Review to add an item. Pending and dismissed items are left out.");
            return;
        }
        var result = await CallAsync(new { op = "output", quotes = excerpts.IsChecked == true });
        minutes.Text = result.GetProperty("text").ToString();
        minutesPane.Show();
        outputActions.Visibility = Visibility.Visible;
    }

    private async Task OutputAsync(bool personal, bool export)
    {
        if (personal && (recipient == null || stale)) throw new InvalidOperationException("Choose a recipient and resolve any draft changes first.");
        if (string.IsNullOrWhiteSpace(personal ? draft.Text : minutes.Text))
            throw new InvalidOperationException(personal ? "Write draft text first." : "Include at least one item in Review first.");
        if (!export && !await ConfirmAsync(personal ? "Copy this follow-up?" : "Copy the reviewed minutes?",
            (personal ? "Only this person's draft is copied. Nothing is sent." : "Includes the source label or path and selected excerpts.") +
            " Windows clipboard history or sync may keep a copy.", "Copy")) return;
        string? path = export ? await NewFileAsync(personal ? "Follow-up" : "Minutes", ".txt") : null;
        if (export && path == null) return;
        var result = await CallAsync(new { op = "output", key = personal ? recipient : null, quotes = excerpts.IsChecked == true, path });
        if (!export)
        {
            var data = new DataPackage();
            data.SetText(result.GetProperty("text").ToString());
            Clipboard.SetContent(data);
        }
        Notify(export ? "Exported text. The workspace is separate." : "Copied text to the clipboard.", InfoBarSeverity.Success);
    }
}
