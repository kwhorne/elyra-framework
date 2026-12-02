// The reference's pages, in the order the docs site lists them. Each page is
// a Markdown file in the repository's docs/ (`docs/ui/<slug>.md`, or `file`),
// and documents the components named here: its `## API` section has a
// `### <Component>` table for each (src/docs.test.js holds it to that).

export const GROUPS = [
  {
    title: "Start",
    pages: [
      { slug: "overview", title: "Overview", file: "ui.md" },
      { slug: "tokens", title: "Design tokens" },
    ],
  },
  {
    title: "Actions",
    pages: [
      { slug: "button", title: "Button", components: ["Button", "ButtonGroup"] },
      { slug: "dropdown", title: "Dropdown", components: ["Dropdown", "MenuItem"] },
    ],
  },
  {
    title: "Forms",
    pages: [
      { slug: "form", title: "Form and Field", components: ["Form", "Field"] },
      { slug: "input", title: "Input and Textarea", components: ["Input", "Textarea"] },
      { slug: "select", title: "Select", components: ["Select"] },
      { slug: "combobox", title: "Combobox", components: ["Combobox"] },
      { slug: "date-picker", title: "DatePicker and DateRangePicker", components: ["DatePicker", "DateRangePicker"] },
      { slug: "checkbox", title: "Checkbox", components: ["Checkbox"] },
      { slug: "switch", title: "Switch", components: ["Switch"] },
      { slug: "radio-group", title: "RadioGroup", components: ["RadioGroup"] },
      { slug: "file-field", title: "FileField", components: ["FileField"] },
      { slug: "microphone", title: "Microphone", components: ["Microphone"] },
    ],
  },
  {
    title: "Overlays",
    pages: [
      { slug: "modal", title: "Modal and Drawer", components: ["Modal", "Drawer"] },
      { slug: "popover", title: "Popover", components: ["Popover"] },
      { slug: "tooltip", title: "Tooltip", components: ["Tooltip"] },
    ],
  },
  {
    title: "Data",
    pages: [
      { slug: "table", title: "Table and Pagination", components: ["Table", "Pagination"] },
      { slug: "badge", title: "Badge", components: ["Badge"] },
      { slug: "avatar", title: "Avatar", components: ["Avatar", "AvatarGroup"] },
      { slug: "presence", title: "Presence", components: ["Presence"] },
      { slug: "tree-view", title: "TreeView", components: ["TreeView"] },
      { slug: "history", title: "History", components: ["History"] },
      { slug: "activity", title: "Activity", components: ["Activity"] },
      { slug: "comments", title: "Comments", components: ["Comments"] },
      { slug: "approval", title: "Approval", components: ["Approval", "ApprovalBadge", "ApproveMany"] },
      { slug: "person", title: "Person", components: ["Person"] },
      { slug: "team", title: "Team and TakeIt", components: ["Team", "TakeIt"] },
      { slug: "away", title: "Away", components: ["Away"] },
      { slug: "due-badge", title: "DueBadge", components: ["DueBadge"] },
      { slug: "stage", title: "Stage and StageBadge", components: ["Stage", "StageBadge"] },
      { slug: "board", title: "Board", components: ["Board"] },
      { slug: "stage-times", title: "StageTimes", components: ["StageTimes"] },
      { slug: "remind", title: "Remind and Reminders", components: ["Remind", "Reminders"] },
      { slug: "inbox", title: "Inbox", components: ["Inbox"] },
      { slug: "watch", title: "Watch", components: ["Watch"] },
      { slug: "kbd", title: "Kbd", components: ["Kbd"] },
      { slug: "stat", title: "Stat and Sparkline", components: ["Stat", "Sparkline"] },
      { slug: "report", title: "Report", components: ["Report"] },
    ],
  },
  {
    title: "Layout",
    pages: [
      { slug: "app-shell", title: "AppShell", components: ["AppShell", "Sidebar", "NavItem", "Toolbar"] },
      { slug: "status-bar", title: "StatusBar", components: ["StatusBar"] },
      { slug: "account-switcher", title: "AccountSwitcher", components: ["AccountSwitcher"] },
      { slug: "breadcrumbs", title: "Breadcrumbs", components: ["Breadcrumbs"] },
      { slug: "split-pane", title: "SplitPane", components: ["SplitPane"] },
      { slug: "tabs", title: "Tabs", components: ["Tabs"] },
      { slug: "card", title: "Card", components: ["Card"] },
      { slug: "separator", title: "Separator", components: ["Separator"] },
    ],
  },
  {
    title: "Feedback",
    pages: [
      { slug: "callout", title: "Callout", components: ["Callout"] },
      { slug: "outbox-drawer", title: "OutboxDrawer", components: ["OutboxDrawer"] },
      { slug: "editing-drawer", title: "EditingDrawer", components: ["EditingDrawer"] },
      { slug: "notification-bell", title: "NotificationBell", components: ["NotificationBell"] },
      { slug: "empty", title: "Empty", components: ["Empty"] },
      { slug: "spinner", title: "Spinner and Skeleton", components: ["Spinner", "Skeleton"] },
      { slug: "progress", title: "Progress", components: ["Progress"] },
    ],
  },
];

export const PAGES = GROUPS.flatMap((group) => group.pages.map((page) => ({ ...page, group: group.title })));

/** The page's Markdown file, relative to the repository's docs/. */
export const fileOf = (page) => page.file ?? `ui/${page.slug}.md`;

/**
 * An example in a page: its name, then its code, which `npm run docs:sync`
 * keeps the same as ui/docs/examples/<name>.svelte.
 */
export const MARKER = /<!-- example: ([\w/-]+) -->\n```svelte\n([\s\S]*?)```/g;
