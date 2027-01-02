// The playground's short examples [WASM-BROWSER-COMPILER]: each is the same program in every syntax.
export const HELLO = {
  ml: `greet name = "Hello, \${name}! 40 + 2 = \${40 + 2}"

main () = print (greet "WebAssembly")
`,
  dart: `void main() {
  print('Hello from Dart on WebAssembly! 40 + 2 = \${40 + 2}');
}
`,
  osp: `fn greet(name) = "Hello, \${name}! 40 + 2 = \${40 + 2}"

fn main() = print(greet("WebAssembly"))
`,
  py: `def greet(name):
    return f"Hello, {name}! 40 + 2 = {40 + 2}"


def main():
    print(greet("WebAssembly"))
`,
};

export const EFFECTS = {
  ml: `type Severity = Info | Alert

effect Audit
    note : string => Unit

tag s = match s
    Info => "INFO"
    Alert => "ALERT"

run () =
    mut lines = ""
    handle Audit
        note entry => lines := lines + entry + "\\n"
    perform Audit.note "[\${tag Info}] compiled in your browser"
    perform Audit.note "[\${tag Alert}] zero server round-trips"
    lines

main () = print (run ())
`,
  dart: `enum Severity { info, alert }

String tag(Severity s) => switch (s) {
  Severity.info => 'INFO',
  Severity.alert => 'ALERT',
};

// Osprey compiles a class whose fields change to an effect, and its instances to that effect's handler.
class Audit {
  String lines = '';

  void note(String entry) {
    lines = '$lines$entry\\n';
  }
}

void main() {
  final audit = Audit();
  audit.note('[\${tag(Severity.info)}] compiled in your browser');
  audit.note('[\${tag(Severity.alert)}] zero server round-trips');
  print(audit.lines);
}
`,
  osp: `type Severity = Info | Alert

effect Audit {
    note: fn(string) -> Unit
}

fn tag(s) = match s {
    Info => "INFO"
    Alert => "ALERT"
}

fn run() = {
    mut lines = ""
    handle Audit {
        note entry => { lines = lines + entry + "\\n" }
    }
    perform Audit.note("[\${tag(Info)}] compiled in your browser")
    perform Audit.note("[\${tag(Alert)}] zero server round-trips")
    lines
}

fn main() = print(run())
`,
  py: `@union
class Severity:
    class Info:
        pass

    class Alert:
        pass


@effect
class Audit:
    def note(entry: str) -> None: ...


def tag(s):
    match s:
        case Info():
            return "INFO"
        case Alert():
            return "ALERT"


@handler(Audit)
class printed:
    def note(entry):
        print(entry)


def run():
    perform(Audit.note(f"[{tag(Info())}] compiled in your browser"))
    perform(Audit.note(f"[{tag(Alert())}] zero server round-trips"))


def main():
    printed(run)
`,
};

export const CALL_THE_PAGE = {
  ml: `extern osprey_web_render (message : string) -> int ![]

osprey_web_dispatch message = osprey_web_render ("event:" + message)

main () = print (osprey_web_render "ready")
`,
  dart: `// osprey: namespace=app
import 'page.dart' as Page;

int osprey_web_dispatch(String message) => Page.render('event:$message');

void main() {
  final int sent = Page.render('ready');
  print(sent);
}
`,
  osp: `extern fn osprey_web_render(message: string) -> int ![]

fn osprey_web_dispatch(message) = osprey_web_render("event:" + message)

fn main() = print(osprey_web_render("ready"))
`,
  py: `@extern
@requires()
def osprey_web_render(message: str) -> int: ...


def osprey_web_dispatch(message):
    return osprey_web_render("event:" + message)


def main():
    print(osprey_web_render("ready"))
`,
};

export const CALL_A_LIBRARY = {
  ml: `extern ferro_abi_version -> int32 ![]
extern ferro_api_fingerprint -> int ![]

main () =
    print "FerroUI answered from C: version \${toInt (ferro_abi_version ())}"
    print "Fingerprint of its functions: \${ferro_api_fingerprint ()}"
`,
  dart: `// osprey: namespace=app
import 'ferro.dart' as Ferro;

void main() {
  final int version = Ferro.version();
  final int fingerprint = Ferro.fingerprint();
  print('FerroUI answered from C: version $version');
  print('Fingerprint of its functions: $fingerprint');
}
`,
  osp: `extern fn ferro_abi_version() -> int32 ![]
extern fn ferro_api_fingerprint() -> int ![]

fn main() = {
    print("FerroUI answered from C: version \${toInt(ferro_abi_version())}")
    print("Fingerprint of its functions: \${ferro_api_fingerprint()}")
}
`,
  py: `@extern
@requires()
def ferro_abi_version() -> int32: ...


@extern
@requires()
def ferro_api_fingerprint() -> int: ...


def main():
    print(f"FerroUI answered from C: version {toInt(ferro_abi_version())}")
    print(f"Fingerprint of its functions: {ferro_api_fingerprint()}")
`,
};

// Dart declares no C function itself, so its two calls out of the program go through an ML module beside it.
const withModule = (path, module) => (code) => ({
  manifest: '[project]\nname = "example"\nentry = "main.dart"\ndefault_namespace = "app"\ndart_sources = ["main.dart"]\n',
  entryPath: "main.dart",
  files: [["main.dart", code], [path, module]],
});
export const PAGE_PROJECT = withModule("page.ospml", `namespace app

extern osprey_web_render (message : string) -> int ![]

module Page
    export render message = osprey_web_render message
`);
export const LIBRARY_PROJECT = withModule("ferro.ospml", `namespace app

extern ferro_abi_version -> int32 ![]
extern ferro_api_fingerprint -> int ![]

module Ferro
    export version () = toInt (ferro_abi_version ())
    export fingerprint () = ferro_api_fingerprint ()
`);
