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
    private readonly TextBlock turnNumber = Caption("");
    private readonly TextBlock turnLabel = Heading("Choose a turn");
    private readonly TextBlock original = Paragraph("");
    private readonly ListView turns = List("Dialogue turns");
    private readonly ComboBox links = Choice("Linked suggestions");
    private readonly ComboBox manualKind = Choice("Manual item type", "Decision", "Action", "Open question", "Date mention");
    private readonly ListView suggestions = List("Review items");
    private readonly ComboBox states = Choice("Review state", "Pending", "Included", "Dismissed", "All states");
    private readonly ComboBox types = Choice("Item type", "All types", "Decision", "Action", "Open question", "Date mention");
    private readonly ComboBox kind = Choice("Type", "Decision", "Action", "Open question", "Date mention");
    private readonly TextBox wording = Editor("Review wording");
    private readonly TextBox owner = new() { PlaceholderText = "Owner (optional)" };
    private readonly TextBox due = new() { PlaceholderText = "Date wording" };
    private readonly TextBlock reviewNumber = Caption("");
    private readonly TextBlock citation = Caption("");
    private readonly TextBlock quote = Paragraph("");
    private readonly TextBlock why = Paragraph("");
    private readonly TextBlock evidence = Paragraph("");
    private readonly ListView people = List("Follow-up recipients");
    private readonly TextBox draft = Editor("Include an item with an owner to prepare their follow-up.");
    private readonly TextBlock draftInfo = Caption("");
    private readonly TextBlock ownerWarning = Paragraph("");
    private readonly TextBlock generated = Paragraph("");
    private readonly StackPanel conflict = new() { Spacing = 6 };
    private readonly TextBox minutes = Editor("Include at least one item in Review to preview the minutes.");
    private readonly CheckBox excerpts = new() { Content = "Include source excerpts", IsChecked = true };
    private readonly TextBlock outputInfo = Caption("");
    private readonly Grid transcript = new();
    private readonly Grid input = new();
    private readonly Grid workspace = new() { Visibility = Visibility.Collapsed };
    private readonly ProgressBar progress = new();
    private readonly TextBlock progressLabel = Caption("");
    private readonly StackPanel progressPanel = new() { Spacing = 6, Visibility = Visibility.Collapsed };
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

    private static ListView List(string label)
    {
        var list = new ListView { IsItemClickEnabled = true };
        AutomationProperties.SetName(list, label);
        return list;
    }

    private static ComboBox Choice(string name, params string[] options)
    {
        var picker = new ComboBox { HorizontalAlignment = HorizontalAlignment.Stretch, PlaceholderText = name };
        AutomationProperties.SetName(picker, name);
        foreach (string value in options) picker.Items.Add(value);
        if (options.Length > 0) picker.SelectedIndex = 0;
        return picker;
    }

    private static StackPanel Bar(params FrameworkElement[] items)
    {
        var panel = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
        foreach (var item in items) panel.Children.Add(item);
        return panel;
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

    private static Grid Pair(FrameworkElement left, FrameworkElement right, bool cards = false)
    {
        var grid = new Grid { ColumnSpacing = cards ? 14 : 8 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star), MinWidth = cards ? 245 : 0 });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(cards ? 2 : 1, GridUnitType.Star) });
        FrameworkElement first = cards ? Card(left) : left;
        FrameworkElement second = cards ? Card(right) : right;
        Grid.SetColumn(second, 1);
        grid.Children.Add(first);
        grid.Children.Add(second);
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
        input.Children.Add(Layout(2, Heading("From transcript to reviewed minutes"),
            Paragraph("Use speaker labels or timed captions. Offline suggestions need your review. No transcript is saved automatically."),
            paste, Bar(Command("Analyze text", () => LoadAsync(false), true),
                ActionButton("Return to meeting", () => { if (loaded) ShowInput(false); else Notify("Open or analyze a transcript first."); return Task.CompletedTask; }))));
        sourceInfo.TextWrapping = TextWrapping.Wrap;
        sourceInfo.MaxLines = 2;
        turnLabel.TextWrapping = TextWrapping.Wrap;
        turnLabel.MaxLines = 2;
        manualKind.SelectedIndex = 1;
        var dialogue = Layout(1, Row(new TextBlock(), search, Command("Find", () => TurnsAsync(0))), turns,
            Row(Command("Back", () => TurnsAsync(turnPage - 1)), turnNumber, Command("Next", () => TurnsAsync(turnPage + 1))));
        var source = Layout(2, turnLabel, Row(Caption("Original lines"), new TextBlock(), Command("Copy citation", CopyTurnAsync)),
            new ScrollViewer { Content = original },
            Row(new TextBlock(), links, Command("Review", OpenLinkedAsync)),
            Row(new TextBlock(), manualKind, Command("Add for review", ManualAsync, true)));
        workspace.Children.Add(Layout(2, title, sourceInfo, Pair(dialogue, source, true)));
        transcript.Children.Add(input);
        transcript.Children.Add(workspace);
        progressPanel.Children.Add(Row(new TextBlock(), progressLabel, ActionButton("Cancel analysis", () =>
        {
            cancelAnalysis = true;
            progressLabel.Text = "Cancelling…";
            return Task.CompletedTask;
        })));
        progressPanel.Children.Add(progress);
        Button Save() => Command("Save workspace", SaveAsync);
        Button History() => Command("Undo / redo", HistoryAsync);
        AddPage("Transcript", "\uE8A5", Layout(1, progressPanel, transcript),
            () => !busy && turnId is int id ? RunAsync(() => TurnAsync(id)) : Task.CompletedTask, Bar(
            ActionButton("Paste", () => { ShowInput(true); return Task.CompletedTask; }),
            Command("Open", () => LoadAsync(true)), History(), Save()));

        var list = Layout(1, Pair(states, types), suggestions,
            Row(Command("Back", () => ItemsAsync(reviewPage - 1)), reviewNumber, Command("Next", () => ItemsAsync(reviewPage + 1))));
        var sourceLines = new Expander
        {
            Header = "Original lines and recognition cue", HorizontalAlignment = HorizontalAlignment.Stretch,
            Content = new ScrollViewer { MaxHeight = 145, Content = Layout(-1, why, evidence) }
        };
        Button Decision(string label, string state, bool primary = false) =>
            ActionButton(label, () => RunAsync(() => ReviewAsync(state), flushReview: false), primary);
        var speakers = Command("…", SpeakerAsync);
        AutomationProperties.SetName(speakers, "Choose a speaker as owner");
        ToolTipService.SetToolTip(speakers, "Choose a speaker as owner");
        var edit = Layout(4, Row(kind, citation, Command("View source", ViewSourceAsync)),
            new ScrollViewer { MaxHeight = 85, Content = quote }, sourceLines,
            Pair(Row(new TextBlock(), owner, speakers), due), wording,
            Bar(Decision("Include & next", "Included", true), Decision("Dismiss", "Dismissed"), Decision("Reopen", "Pending")));
        AddPage("Review", "\uE73A", Pair(list, edit, true), () => RefreshAsync(() => ItemsAsync(reviewPage)), Bar(History(), Save()));

        conflict.Children.Add(Paragraph("Included items changed. Compare the new suggestion before copying or exporting."));
        conflict.Children.Add(new ScrollViewer { Content = generated, MaxHeight = 110 });
        conflict.Children.Add(Command("Keep my edited draft", () => ResolveAsync("keep"), true));
        conflict.Visibility = Visibility.Collapsed;
        var follow = Layout(2, draftInfo, conflict, draft, Bar(Command("Reset", () => ResolveAsync("reset")),
            Command("Copy", () => OutputAsync(true, false)), Command("Export text", () => OutputAsync(true, true))));
        AddPage("Follow-ups", "\uE715", Pair(Layout(1, Heading("Recipients"), people, ownerWarning,
            Command("Linked review items", LinksAsync), Caption("Drafts only. Nothing is sent.")), follow, true),
            () => RefreshAsync(DraftsAsync), Bar(History(), Save()));
        minutes.IsReadOnly = true;
        AddPage("Minutes", "\uE8A9", Layout(1, Row(excerpts, outputInfo, new TextBlock()), minutes,
            Paragraph("The export includes the source path or pasted-text label. It does not save your workspace.")),
            () => RefreshAsync(PreviewAsync), Bar(Command("Copy", () => OutputAsync(false, false)),
                Command("Export text", () => OutputAsync(false, true), true), Save()));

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
            citation.Text = "Edited  ·  pending review";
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

    private void Status() =>
        Title = $"{(dirty || paste.Text.Length > 0 ? "*" : "")}{(loaded ? title.Text : "Meeting")} — Rusty Minutes";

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
        states.IsEnabled = types.IsEnabled = excerpts.IsEnabled = !busy;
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
            var caption = Paragraph(row.GetProperty("summary").ToString());
            caption.IsTextSelectionEnabled = false;
            caption.MaxLines = 3;
            caption.TextTrimming = TextTrimming.CharacterEllipsis;
            var item = new ListViewItem { Tag = id, Content = Layout(-1, Caption(row.GetProperty("label").ToString()), caption),
                HorizontalContentAlignment = HorizontalAlignment.Stretch, Padding = new Thickness(8) };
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
        turnNumber.Text = $"{turnPage + 1} / {turnPages}";
        turnId = FillList(turns, result, preferred);
        if (turnId is int id) await TurnAsync(id);
        else { turnLabel.Text = "No matching dialogue"; original.Text = ""; links.Items.Clear(); }
    }

    private async Task TurnAsync(int id)
    {
        var turn = await CallAsync(new { op = "turn", id });
        turnId = id;
        turnLabel.Text = turn.GetProperty("label").ToString();
        original.Text = turn.GetProperty("original").ToString();
        links.Items.Clear();
        foreach (var row in turn.GetProperty("linked").EnumerateArray())
            links.Items.Add(new ComboBoxItem { Tag = row.GetProperty("id").GetInt32(), Content = $"{row.GetProperty("kind")} · {row.GetProperty("state")}" });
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
        if (!loaded) { quote.Text = "Analyze a transcript first."; return; }
        if (page < 0 || (page != 0 && page >= reviewPages && reveal == null)) return;
        var result = await CallAsync(new { op = "items", page, select = reveal, after,
            state = states.SelectedIndex == 3 ? null : states.SelectedItem as string,
            kind = types.SelectedIndex == 0 ? null : types.SelectedItem as string });
        reviewPage = result.GetProperty("page").GetInt32();
        reviewPages = result.GetProperty("pages").GetInt32();
        reviewNumber.Text = $"{reviewPage + 1} / {reviewPages}";
        int? selected = result.GetProperty("selected").ValueKind == JsonValueKind.Number ? result.GetProperty("selected").GetInt32() : null;
        itemId = FillList(suggestions, result, selected);
        reveal = null;
        if (itemId is int id) await ItemAsync(id);
        else
        {
            sourceTurn = null;
            quote.Text = "No matching items. Change filters or add one from Transcript.";
            citation.Text = why.Text = evidence.Text = wording.Text = owner.Text = due.Text = "";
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
            sourceTurn = item.GetProperty("turn").GetInt32();
            citation.Text = result.GetProperty("label").ToString();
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
        if (!loaded) return;
        int unassigned = (await CallAsync(new { op = "overview" })).GetProperty("unassigned").GetInt32();
        ownerWarning.Text = unassigned == 0 ? "" : $"{unassigned} actions lack an owner and appear only in the minutes.";
        ownerWarning.Visibility = ShowIf(unassigned > 0);
        var result = await CallAsync(new { op = "drafts" });
        foreach (var person in result.EnumerateArray())
        {
            string key = person.GetProperty("key").ToString();
            var item = new ListViewItem { Tag = key, Content = $"{person.GetProperty("name")}  ·  {person.GetProperty("count")}" +
                (person.GetProperty("stale").GetBoolean() ? "  ·  Review" : person.GetProperty("edited").GetBoolean() ? "  ·  Edited" : "  ·  Generated") };
            people.Items.Add(item);
            if (key == recipient) people.SelectedItem = item;
        }
        if (people.SelectedIndex == -1 && people.Items.Count > 0) people.SelectedIndex = 0;
        if (people.SelectedItem is ListViewItem { Tag: string who }) await DraftAsync(who);
        else { recipient = null; draft.Text = draftInfo.Text = ""; conflict.Visibility = Visibility.Collapsed; }
    }

    private async Task DraftAsync(string key)
    {
        var result = await CallAsync(new { op = "draft", key });
        binding = true;
        try
        {
            recipient = key;
            draftInfo.Text = $"To: {result.GetProperty("recipient")}  ·  Edit and verify before copying";
            draft.Text = result.GetProperty("text").ToString();
            generated.Text = result.GetProperty("generated").ToString();
            stale = result.GetProperty("stale").GetBoolean();
            conflict.Visibility = ShowIf(stale);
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
        if (!loaded) return;
        var info = await CallAsync(new { op = "overview" });
        outputInfo.Text = $"{info.GetProperty("included")} included  ·  {info.GetProperty("pending")} pending";
        if (info.GetProperty("included").GetInt32() == 0) return;
        var result = await CallAsync(new { op = "output", quotes = excerpts.IsChecked == true });
        minutes.Text = result.GetProperty("text").ToString();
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
