// A stand-in for the `vscode` module: it keeps what the extension puts on the
// screen and lets a test act as the person. Only what the extension calls is
// here. Anything else, such as the many classes that the language client
// extends when it loads, is an empty class.
import { readFileSync } from 'node:fs'

const disposable = (dispose = () => {}) => ({ dispose })

class Disposable {
  constructor(dispose) {
    this.dispose = dispose
  }
  static from(...all) {
    return new Disposable(() => all.forEach((one) => one.dispose()))
  }
}

class EventEmitter {
  listeners = new Set()
  event = (listener) => {
    this.listeners.add(listener)
    return disposable(() => this.listeners.delete(listener))
  }
  fire = (value) => this.listeners.forEach((listener) => listener(value))
  dispose = () => this.listeners.clear()
}

class ThemeColor {
  constructor(id) {
    this.id = id
  }
}

class ThemeIcon {
  constructor(id, color) {
    Object.assign(this, { id, color })
  }
}

class Position {
  constructor(line, character) {
    Object.assign(this, { line, character })
  }
}

class Range {
  constructor(start, end) {
    Object.assign(this, { start, end })
  }
}

const file = (fsPath) => ({ fsPath, toString: () => `file://${fsPath}` })

/** The editor with `root` open, and `settings` as a person made them. */
export function editor(root, settings) {
  const events = { settings: new EventEmitter(), folders: new EventEmitter(), changed: new EventEmitter(), created: new EventEmitter(), deleted: new EventEmitter() }
  const seen = { commands: new Map(), trees: new Map(), status: undefined, tooltips: [], panels: [], messages: [], opened: [], clipboard: '', asked: new Set(), ran: [] }
  const answers = []
  const say = (text) => void seen.messages.push(text)

  const set = async (name, value) => {
    settings[name] = value
    events.settings.fire({ affectsConfiguration: (section) => section === 'overwatch' })
  }
  const configuration = () => ({
    get: (name) => {
      seen.asked.add(name)
      return settings[name]
    },
    inspect: () => ({}),
    update: set,
  })

  const createPanel = (type, title) => {
    const inbox = new EventEmitter()
    const closed = new EventEmitter()
    const panel = {
      type,
      title,
      sent: [],
      reveal: () => {},
      onDidDispose: closed.event,
      dispose: () => closed.fire(),
      say: (message) => inbox.fire(message),
      webview: { html: '', cspSource: 'test:', asWebviewUri: (uri) => uri, onDidReceiveMessage: inbox.event, postMessage: (message) => panel.sent.push(message) },
    }
    seen.panels.push(panel)
    return panel
  }

  const api = {
    Disposable,
    EventEmitter,
    ThemeColor,
    ThemeIcon,
    Position,
    Range,
    TreeItem: class {
      constructor(label) {
        this.label = label
      }
    },
    Uri: { file },
    ViewColumn: { One: 1 },
    StatusBarAlignment: { Left: 1 },
    ConfigurationTarget: { Global: 1, Workspace: 2 },
    ColorThemeKind: { Light: 1, Dark: 2, HighContrast: 3, HighContrastLight: 4 },
    env: { clipboard: { writeText: async (text) => void (seen.clipboard = text) } },
    commands: {
      registerCommand: (name, run) => {
        seen.commands.set(name, run)
        return disposable()
      },
      executeCommand: async (name, ...rest) => {
        seen.ran.push([name, ...rest])
        await seen.commands.get(name)?.(...rest)
      },
    },
    workspace: {
      workspaceFolders: [{ uri: file(root) }],
      getConfiguration: configuration,
      onDidChangeConfiguration: events.settings.event,
      onDidChangeWorkspaceFolders: events.folders.event,
      createFileSystemWatcher: () => ({ onDidChange: events.changed.event, onDidCreate: events.created.event, onDidDelete: events.deleted.event, dispose: () => {} }),
    },
    window: {
      activeColorTheme: { kind: 2 },
      createStatusBarItem: () => (seen.status = { show: () => void seen.tooltips.push(seen.status.tooltip), dispose: () => {} }),
      registerTreeDataProvider: (view, provider) => {
        seen.trees.set(view, provider)
        return disposable()
      },
      createWebviewPanel: createPanel,
      showQuickPick: async (items) => {
        const label = answers.shift()
        return items.find((item) => item.label === label)
      },
      showInformationMessage: say,
      showErrorMessage: say,
      setStatusBarMessage: say,
      showTextDocument: async (uri, { selection }) => void seen.opened.push(`${uri.fsPath}:${selection.start.line + 1}`),
    },
  }

  const rows = (view) => {
    const provider = seen.trees.get(view)
    return provider.getChildren().map((row) => ({ row, item: provider.getTreeItem(row) }))
  }
  return {
    module: new Proxy(api, { get: (known, name) => (name in known ? known[name] : class {}) }),
    seen,
    events,
    rows,
    labels: (view) => rows(view).map(({ item }) => `${item.label}: ${item.description}`),
    choose: (label) => void answers.push(label),
    set,
    run: (name, ...rest) => seen.commands.get(`overwatch.${name}`)(...rest),
    changed: (kind, ...paths) => paths.forEach((path) => events[kind].fire(file(path))),
  }
}

/** The settings of `manifest` with their defaults, by name without the section. */
export const defaults = (manifest) => {
  const { properties } = JSON.parse(readFileSync(manifest, 'utf8')).contributes.configuration
  return Object.fromEntries(Object.entries(properties).map(([name, { default: value }]) => [name.replace('overwatch.', ''), value]))
}
