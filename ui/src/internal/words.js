// Every word @elyra/ui shows, in English (RFC 0056).
//
// Each is also `elyra.<component>.<word>` in `framework/lang/en.json` (a test
// keeps the two the same), and the app's catalog translates it: its own
// message for the key, else the framework's Norwegian, else this English. A
// component's `labels` prop wins over all of them, for that one instance.
//
// A word with parameters is `[message, ...names]`: the component calls it
// with the values in that order (`words.noMatch(term)`). Or `[message, fn]`,
// where `fn` turns the call's arguments into the parameters. `:count` picks
// the plural segment, as `$tc` does.

import { fromStore } from "svelte/store";
import { frameworkWords, phrase } from "@elyra/runtime";

const people = (names) => ({ count: names.length, first: names[0] ?? "", second: names[1] ?? "" });

export const WORDS = {
  accounts: {
    signOut: ["Sign out of :host", "host"],
    signOutAll: "Sign out of all",
    add: "Add an account…",
    pending: [
      "{0} Changes made on :host haven't been sent yet. Sign out and discard them?|{1} A change made on :host hasn't been sent yet. Sign out and discard it?|[2,*] :count changes made on :host haven't been sent yet. Sign out and discard them?",
      "host",
      "count",
    ],
    pendingAll: "Some changes haven't been sent yet. Sign out of every server and discard them?",
    discard: "Sign out and discard",
    waiting: [":count waiting", "count"],
    refused: [":count refused", "count"],
    attention: "Changes refused on another server",
  },
  avatargroup: {
    label: "People",
    more: [":count more: :names", "count", "names"],
  },
  breadcrumbs: {
    label: "Breadcrumb",
  },
  callout: {
    dismiss: "Dismiss",
  },
  combobox: {
    placeholder: "Search…",
    empty: "No matches",
    searching: "Searching…",
    busy: "Searching",
    clear: "Clear",
    keysTitle: "This search field",
    keyNext: "Show the options, or the next one",
    keyPrevious: "The previous option",
    keyPick: "Pick the option",
    keyClose: "Close the list, the choice as it was",
  },
  datepicker: {
    choose: "Choose date",
    chooseWith: ["Choose date, :date", "date"],
    clear: "Clear",
    previous: "Previous month",
    next: "Next month",
    today: "Today",
    keysTitle: "This date",
    keyOpen: "Open the calendar",
    keyDay: "A day, or a week",
    keyWeekEnds: "The week's first or last day",
    keyMonth: "A month (Shift: a year)",
    keyPick: "Pick the day",
    keyClose: "Close the calendar",
    inCalendar: "In the calendar",
  },
  daterange: {
    dates: "Dates",
    start: "Start date",
    end: "End date",
    choose: "Choose dates",
    chooseWith: ["Choose dates, :range", "range"],
    from: ["From :date", "date"],
    until: ["Until :date", "date"],
    between: [":start to :end", "start", "end"],
    clear: "Clear",
    presets: "Ranges",
    previous: "Previous month",
    next: "Next month",
    pickFirst: "Pick the first day",
    pickLast: "Pick the last day",
    today: "Today",
    last7: "Last 7 days",
    last30: "Last 30 days",
    thisMonth: "This month",
    lastMonth: "Last month",
    thisYear: "This year",
  },
  editing: {
    title: "Editing",
    open: "Open",
    saving: "Saving",
    saved: "Saved",
    waiting: "Waiting",
    conflict: "Changed on the server",
    denied: "Not allowed",
    failed: "Refused",
    showInFinder: "Show in Finder",
    showInFolder: "Show in folder",
    unsaved: [
      "The last save of :name hasn't reached the server. Stop editing it anyway? That save is lost.",
      "name",
    ],
    stop: "Stop editing",
    keepMine: "Keep mine",
    takeTheirs: "Take theirs",
    show: "Open",
    done: "Done",
    emptyTitle: "Nothing open",
    emptyDescription: "No file is open in another app.",
    needsYou: "Needs you",
    openHeading: "Open",
    savedAt: ["Last saved to the server :when", "when"],
  },
  empty: {
    title: "Nothing here yet",
  },
  filefield: {
    choose: "Choose a file…",
    replace: "Replace…",
    remove: "Remove",
    keep: "Keep the current one",
    none: "No file",
    drop: "or drop one on the window",
  },
  activity: {
    activity: "Activity",
    today: "Today",
    yesterday: "Yesterday",
    createdRecord: [":name created :one", "name", "one"],
    changedRecord: [":name changed :one", "name", "one"],
    deletedRecord: [":name deleted :one", "name", "one"],
    restoredRecord: [":name restored :one", "name", "one"],
    changedMany: [":name changed :count :many", "name", "count", "many"],
    deletedMany: [":name deleted :count :many", "name", "count", "many"],
    restoredMany: [":name restored :count :many", "name", "count", "many"],
    showRows: ["Show the :count", "count"],
    hideRows: "Hide them",
    who: "Who",
    which: "Which",
    what: "What",
    when: "When",
    everyone: "Everyone",
    everything: "Everything",
    allChanges: "All changes",
    created: "Created",
    updated: "Changed",
    deleted: "Deleted",
    restored: "Restored",
    anyTime: "Any time",
    lastWeek: "The last 7 days",
    lastMonth: "The last 30 days",
    noActivity: "Nothing has happened yet",
    showMore: "Show more",
    loading: "Loading the activity",
  },
  history: {
    history: "History",
    created: [":name created it", "name"],
    updated: [":name changed it", "name"],
    deleted: [":name deleted it", "name"],
    restored: [":name restored it", "name"],
    changedFrom: [":field from :before to :after", "field", "before", "after"],
    set: [":field set to :value", "field", "value"],
    emptied: [":field emptied", "field"],
    batch: ["{1} with 1 other|[2,*] with :count others", "count"],
    theApp: "The app",
    showMore: "Show more",
    noHistory: "No changes yet",
    empty: "(empty)",
    yes: "Yes",
    no: "No",
    loading: "Loading the history",
  },
  microphone: {
    button: "Dictate",
    recording: "Recording",
    transcribing: "Transcribing…",
    hint: "Click, or hold, to talk",
  },
  modal: {
    close: "Close",
  },
  notifications: {
    unread: [":count unread", "count"],
    markAll: "Mark all read",
    more: "More",
    all: "See all",
    empty: "Nothing yet",
    offline: "Offline: this is the list as it was. Reading one is sent once you're back.",
    untitled: "Notification",
    justNow: "just now",
  },
  outbox: {
    title: "Changes",
    write: [":verb :path", "verb", "path"],
    create: "Create",
    update: "Update",
    delete: "Delete",
    conflict: "Changed meanwhile",
    validation: "Not valid",
    denied: "Not allowed",
    gone: "Gone",
    refused: "Refused",
    emptyTitle: "Nothing waiting",
    emptyDescription: "Every change has reached the server.",
    refusedHeading: "Refused",
    waitingHeading: "Waiting",
    keepMine: "Keep mine",
    takeTheirs: "Take theirs",
    sendAgain: "Send again",
    discard: "Discard",
    discardConfirm: "Discard this change? It won't be sent.",
    saved: ["Saved :when", "when"],
    tried: ["{1} tried once|[2,*] tried :count times", "count"],
  },
  pagination: {
    label: "Pagination",
    previous: "Previous",
    next: "Next",
    page: ["Page :page", "page"],
  },
  presence: {
    label: "Also here",
    editing: ["{1} :first is editing|{2} :first and :second are editing|[3,*] :count people are editing", people],
    note: "editing",
    follow: "Follow…",
    following: ["Following :name", "name"],
    away: [":name is somewhere you can't follow", "name"],
    asking: ["Asking :name…", "name"],
    followedBy: ["{1} :first is following you|[2,*] :count people are following you", people],
    stop: "Stop",
  },
  select: {
    placeholder: "Choose…",
    search: "Search…",
    searchLabel: "Search the options",
    empty: "No matches",
  },
  report: {
    page: ["Page :page of :pages", "page", "pages"],
  },
  shell: {
    main: "Main",
  },
  sidebar: {
    label: "Main",
  },
  sparkline: {
    empty: "No data",
    summary: ["From :first to :last, between :min and :max", "first", "last", "min", "max"],
  },
  spinner: {
    label: "Loading",
  },
  splitpane: {
    label: "Resize",
    keysTitle: "These panes",
    keyMove: "Move the divider (Shift: further)",
    keyAllTheWay: "All the way",
    keyBack: "Back to its own size",
    onDivider: "On the divider",
  },
  statusbar: {
    label: "Status",
    offline: "Offline",
    offlineSince: ["Offline since :time", "time"],
    offlineSimulated: "Offline (simulated)",
    uploading: "Uploading",
    downloading: "Downloading",
    uploadingName: ["Uploading :name", "name"],
    downloadingName: ["Downloading :name", "name"],
    pending: ["{1} 1 change waiting|[2,*] :count changes waiting", "count"],
    refused: ["{1} 1 change refused|[2,*] :count changes refused", "count"],
    needYou: ["{1} 1 file needs you|[2,*] :count files need you", "count"],
    saving: "Saving",
    savingName: ["Saving :name", "name"],
    waitingSaves: ["{1} 1 save waiting|[2,*] :count saves waiting", "count"],
    editingOne: ["Editing :name", "name"],
    editingMany: ["Editing :count files", "count"],
    assistant: "Assistant",
  },
  table: {
    search: "Search…",
    failed: "Couldn't load this list",
    empty: "Nothing here yet",
    noMatch: ["Nothing matches “:term”", "term"],
    total: [":count in all", "count"],
    previous: "Previous",
    next: "Next",
    page: ["Page :page", "page"],
    selected: [":count selected", "count"],
    clear: "Clear",
    searchLabel: "Search",
    selectAll: "Select all on this page",
    selectRow: ["Select :row", (row, name) => ({ row: name })],
    resize: ["Resize :column", "column"],
    pending: "Not sent yet",
    actions: "Actions",
    // Taking it out (RFC 0066).
    copy: ["{1} Copy row|[2,*] Copy :count rows", "count"],
    copyTable: "Copy table",
    saveCsv: "Save as CSV…",
    copied: "Copied",
    exportFailed: ["Couldn't copy or save the table: :message", "message"],
    // Totals (RFC 0067).
    totalRow: "Total",
    pageTotal: "This page",
    selectedTotal: ["Selected (:count)", "count"],
    // Columns the user picks (RFC 0068).
    columns: "Columns",
    resetColumns: "Reset columns",
    moveUp: "Move up",
    moveDown: "Move down",
    moved: [":column moved to :at of :count", "column", "at", "count"],
    sortedBy: ["Sorted by :column", "column"],
    // Filters (RFC 0069).
    filter: ["Filter :column", "column"],
    filtered: ["Filter :column (filtered)", "column"],
    filters: "Filters",
    apply: "Apply",
    clearFilter: "Clear",
    removeFilter: ["Remove :filter", "filter"],
    clearFilters: "Clear filters",
    from: "From",
    to: "To",
    atLeast: [":value or more", "value"],
    atMost: [":value or less", "value"],
    between: [":min – :max", "min", "max"],
    shown: [":count of :total shown", "count", "total"],
    // Saved views (RFC 0070).
    views: "Views",
    allRows: "All",
    saveView: "Save view…",
    saveViewAgain: "Save",
    saveAsNew: "Save as new view…",
    renameView: "Rename view…",
    deleteView: "Delete view",
    viewName: "Name the view",
    changed: [":view (changed)", "view"],
    viewIs: ["View: :view", "view"],
    // Every row out (RFC 0073).
    copyAll: ["{1} Copy the row|[2,*] Copy all :count rows", "count"],
    saveAll: ["{1} Save the row as CSV…|[2,*] Save :count rows as CSV…", "count"],
    fetching: ["Fetching rows… :taken of :total", "taken", "total"],
    fetchingLabel: "Fetching every row",
    fetched: [":count rows fetched", "count"],
    fetchCancelled: "Stopped fetching the rows",
    fetchBusy: "The rows are still being fetched",
    fetchMany: ["Fetch :count rows? It can take a while.", "count"],
    fetchOk: "Fetch them",
    // Every match selected (RFC 0077).
    allOnPage: ["{1} The row on this page is selected.|[2,*] All :count on this page are selected.", "count"],
    selectEveryMatch: ["Select all :count that match", "count"],
    everyMatchSelected: ["{1} The one that matches is selected|[2,*] All :count that match are selected", "count"],
    selecting: ["Selecting rows… :taken of :total", "taken", "total"],
    selectingLabel: "Selecting every match",
    selectFailed: ["Couldn't select every match: :message", "message"],
    // Editing in the table (RFC 0078).
    editCell: [":column of :row", "column", "row"],
    saveFailed: ["Couldn't save :column: :message", "column", "message"],
    notANumber: "Not a number",
    notADate: "Not a date",
    notAnOption: "Not one of the options",
    emptied: [":column emptied", "column"],
    // Many cells at once (RFC 0079).
    rangeSize: [":count cells selected (:rows × :columns)", (rows, columns) => ({ count: rows * columns, rows, columns })],
    pasted: ["{0} Nothing pasted.|{1} Pasted 1 cell.|[2,*] Pasted :count cells.", "count"],
    cantChange: ["{1} 1 can't be changed.|[2,*] :count can't be changed.", "count"],
    didntFit: ["{1} 1 row didn't fit.|[2,*] :count rows didn't fit.", "count"],
    pasteRefused: ["Nothing pasted. :row, :column: :why.", "row", "column", "why"],
    notYesNo: "Not yes or no",
    yes: "Yes",
    no: "No",
    filled: ["{0} Nothing filled.|{1} Filled 1 cell.|[2,*] Filled :count cells.", "count"],
    emptiedCells: ["{0} Nothing emptied.|{1} Emptied 1 cell.|[2,*] Emptied :count cells.", "count"],
    saving: ["Saving rows… :done of :total", "done", "total"],
    savingLabel: "Saving the changes",
    savedSome: ["Couldn't save :failed of :total rows.", "failed", "total"],
    undid: ["{0} Nothing undone.|{1} Undid 1 cell.|[2,*] Undid :count cells.", "count"],
    redid: ["{0} Nothing redone.|{1} Redid 1 cell.|[2,*] Redid :count cells.", "count"],
    changedSince: ["{1} 1 was changed since, and is left as it is.|[2,*] :count were changed since, and are left as they are.", "count"],
    nothingToUndo: "Nothing to undo",
    nothingToRedo: "Nothing to redo",
    // A value for the selected rows (RFC 0080).
    set: "Set",
    setColumn: ["Set :column", "column"],
    setFor: ["{1} Set for 1 row|[2,*] Set for :count rows", "count"],
    setConfirm: ["{1} Set :column to :value for 1 row? It isn't on this page.|[2,*] Set :column to :value for :count rows? :off of them aren't on this page.", (column, value, count, off) => ({ column, value, count, off })],
    setDone: ["{0} Nothing set.|{1} Set :column for 1 row.|[2,*] Set :column for :count rows.", (column, count) => ({ column, count })],
    notLoaded: ["{1} 1 selected row isn't loaded.|[2,*] :count selected rows aren't loaded.", "count"],
    emptyValue: "(empty)",
    // A new row (RFC 0081).
    newRow: "New row…",
    addedMark: "Added",
    addedRows: ["{0} No rows added.|{1} Added 1 row.|[2,*] Added :count rows.", "count"],
    addRows: ["Add :count rows?", "count"],
    add: "Add",
    addedSome: ["{0} No rows added. :failed couldn't be added.|{1} Added 1 row. :failed couldn't be added.|[2,*] Added :count rows. :failed couldn't be added.", (count, failed) => ({ count, failed })],
    adding: ["Adding rows… :done of :total", "done", "total"],
    addingLabel: "Adding the rows",
    removeAdded: ["Remove the :count rows just added?", "count"],
    remove: "Remove",
    removed: ["{0} No rows removed.|{1} Removed 1 row.|[2,*] Removed :count rows.", "count"],
    notAdded: ["Couldn't add the row: :message", "message"],
    notRemoved: ["Couldn't remove the row: :message", "message"],
    line: ["Line :n", "n"],
    draftDropped: "The new row is cleared",
    // A related record in a cell (RFC 0082).
    refNotFound: ["no :name found", "name"],
    refMany: ["more than one :name found", "name"],
    // A filter by a related record (RFC 0083).
    addFilterValue: ["Find :column", "column"],
    removeFilterValue: ["Remove :name", "name"],
    chipMore: ["{1} :first and 1 more|[2,*] :first and :count more", (first, count) => ({ first, count })],
    // The keys, shown (RFC 0085).
    thisTable: "This table",
    keyCells: "Move between cells",
    keyRowEnds: "The row's first or last cell",
    keyEdit: "Edit the cell",
    keySaveDown: "Save, and go down",
    keySaveNext: "Save, and go to the next or previous cell",
    keyLeave: "Leave it as it was",
    keyEmpty: "Empty the cell, or the range",
    keyToggle: "Check or uncheck",
    keyRange: "Mark a range of cells",
    keyPaste: "Paste a block from a spreadsheet",
    keyFill: "Fill down",
    keyUndo: "Undo",
    keyRedo: "Redo",
    keySetSelected: "The value for every selected row",
    keyAddRow: "Add the new row",
    keyClearRow: "Clear the new row",
    keyRows: "The next or previous row",
    keyOpen: "Open the row",
    keySelect: "Select the row",
    keySelectAll: "Select the page; again, every match",
    keyClearSelection: "Clear the selection",
    keyQuickLook: "Quick Look",
    keyCopy: "Copy the row, the selected rows or the range",
    keyMenu: "The row's menu",
    whileEditing: "While editing",
    whileEditingSelected: "While editing a selected row",
    onACheckbox: "On a checkbox",
    inNewRow: "In the new row",
    // The trash (RFC 0088).
    trash: "Trash",
    trashCallout: "Deleted rows. Restore them to use them again.",
    restoreSelected: "Restore",
    restoring: ["Restoring… :done of :total", "done", "total"],
    restoringLabel: "Restoring the rows",
    restoredRows: ["{0} Nothing restored.|{1} Restored 1 row.|[2,*] Restored :count rows.", "count"],
    notRestored: ["{1} 1 couldn't be restored.|[2,*] :count couldn't be restored.", "count"],
    undoHint: [":key to undo.", "key"],
    deletedAt: "Deleted",
    // Many rows deleted (RFC 0087).
    deleteSelected: "Delete",
    deleteAsk: ["{1} Delete 1 row? This can't be undone.|[2,*] Delete :count rows? This can't be undone.", "count"],
    deleteAskSoft: ["{1} Delete 1 row? It can be restored.|[2,*] Delete :count rows? They can be restored.", "count"],
    cantDelete: ["{1} 1 can't be deleted.|[2,*] :count can't be deleted.", "count"],
    deleting: ["Deleting… :done of :total", "done", "total"],
    deletingLabel: "Deleting the rows",
    deletedRows: ["{0} Nothing deleted.|{1} Deleted 1 row.|[2,*] Deleted :count rows.", "count"],
    notDeleted: ["{1} 1 couldn't be deleted.|[2,*] :count couldn't be deleted.", "count"],
    cancel: "Cancel",
    // Grouped rows (RFC 0074).
    groupBy: ["Group by :column", "column"],
    ungroup: "Don't group",
    groupedBy: ["Grouped by :column", "column"],
    ungrouped: "Not grouped",
    groupCount: ["{1} :count row|[2,*] :count rows", "count"],
    thisPage: "(this page)",
    noGroup: "(None)",
    selectGroup: ["Select :group", "group"],
    folded: [":group folded", "group"],
    unfolded: [":group unfolded", "group"],
    allFolded: "Every group folded",
    allUnfolded: "Every group unfolded",
    // Pinned columns (RFC 0075).
    pin: ["Pin :column", "column"],
    unpin: ["Unpin :column", "column"],
    pinned: [":column pinned", "column"],
    unpinned: [":column unpinned", "column"],
    isPinned: "pinned",
    // Views on the server (RFC 0076).
    sharedViews: "Shared",
    myViews: "Mine",
    sharedBy: ["Shared by :owner", "owner"],
    shareView: "Share with the team",
    unshareView: "Stop sharing",
    viewShared: [":view shared with the team", "view"],
    viewUnshared: [":view no longer shared", "view"],
    deleteSharedView: ["Delete :view? The team loses it too.", "view"],
    viewFailed: ["Couldn't save the view: :message", "message"],
    viewGone: [":view is gone", "view"],
  },
  tabs: {
    keysTitle: "These tabs",
    keyNext: "The next or previous tab",
    keyEnds: "The first or last tab",
  },
  treeview: {
    loading: "Loading…",
    failed: "Couldn't load this.",
    retry: "Try again",
    keysTitle: "This tree",
    keyRows: "The next or previous item",
    keyOpenBranch: "Open it, or go to its first child",
    keyCloseBranch: "Close it, or go to its parent",
    keyEnds: "The first or last item",
    keySelect: "Select it",
    keySiblings: "Open all on its level",
    keyTypeahead: "The next that starts with what's typed",
  },
};

/** The English message of a word: `"Clear"`, or the first of `[message, ...]`. */
export const englishOf = (entry) => (Array.isArray(entry) ? entry[0] : entry);

/** The parameters a call of a word gives its message. */
function paramsOf(entry, args) {
  const [, ...how] = entry;
  if (typeof how[0] === "function") return how[0](...args);
  return Object.fromEntries(how.map((name, i) => [name, args[i] ?? ""]));
}

/**
 * The words of one component: `words.clear` is a string, a word with
 * parameters a function (`words.noMatch(term)`). Each reads `labels()` first,
 * then the app's catalog, then the English, and follows the locale.
 *
 * Call it while the component is set up. `table` is another package's
 * words in the same form (`@elyra/charts`'), `elyra.<component>.<word>` too.
 */
export function useWords(component, labels = () => ({}), table = WORDS) {
  const english = table[component];
  if (!english) throw new Error(`@elyra/ui: no words for \`${component}\``);
  const catalog = fromStore(frameworkWords);
  const words = {};
  for (const [name, entry] of Object.entries(english)) {
    const say = (args) => {
      const own = labels()?.[name];
      if (own !== undefined) return typeof own === "function" ? own(...args) : own;
      const { locale, message } = catalog.current;
      const found = message(`elyra.${component}.${name}`);
      const params = Array.isArray(entry) ? paramsOf(entry, args) : {};
      // A count that isn't one (none known yet) takes the `{0}` segment.
      if ("count" in params && typeof params.count !== "number") params.count = Number(params.count) || 0;
      return phrase(found ?? englishOf(entry), params, found === undefined ? "en" : locale);
    };
    Object.defineProperty(words, name, {
      enumerable: true,
      get: () => (Array.isArray(entry) ? (...args) => say(args) : say([])),
    });
  }
  return words;
}

/** The app's locale once its catalog has loaded, else `undefined` (the webview's). */
export function useAppLocale() {
  const catalog = fromStore(frameworkWords);
  return () => catalog.current.locale || undefined;
}
