# osprey: flavor=python
# osprey: namespace=chromecast
# osprey: module=Discovery
"""Finding Cast devices on the local network.

`browse` reads a `dns-sd -Z _googlecast._tcp local` transcript: each device
has an SRV record (port and host) and a TXT record whose `fn=` entry is its
friendly name. `Dns.discover` runs that browse through the system shell;
a user interface can instead ask its host to run `dns-sd` and hand the
transcript to `browse`. Host names end in `.local`, which the system
resolver answers over multicast DNS, so a device's host can be passed
straight to `Session.open`.
"""

__all__ = ["Device", "browse", "named"]

class Device:
    """A Cast device: its friendly name, host name and CAST v2 port."""
    name: str
    host: str
    port: int


def word(ws, i):
    """Word `i` of a split line, "" past its end."""
    return unwrap_or(listGet(ws, i), "")


def record_lines(text, kind):
    """Each line whose second word is `kind`, split into words."""
    return filterList(mapList(lines(text), words), lambda ws: word(ws, 1) == kind)


def friendly_name(line):
    """The `fn=` value of a TXT line, with `\\ ` read as a space."""
    after = unwrap_or(listGet(unwrap_or(split(line, "\"fn="), []), 1), "")
    raw = unwrap_or(listGet(unwrap_or(split(after, "\""), []), 0), "")
    return unwrap_or(replace(raw, "\\ ", " "), raw)


def bare_host(host):
    """A host name without its trailing dot."""
    return take(host, length(host) - 1) if endsWith(host, ".") else host


def device_for(srv, key, name):
    """The device a TXT record names, completed from the SRV record of its key."""
    found = filterList(srv, lambda ws: word(ws, 0) == key)
    ws = unwrap_or(listGet(found, 0), [])
    return Device(name=name, host=bare_host(word(ws, 5)), port=unwrap_or(parseInt(word(ws, 4)), 0))


def has_srv(srv, key):
    return len(filterList(srv, lambda ws: word(ws, 0) == key)) > 0


def txt_lines(text):
    """Every TXT line with its `fn=` entry, unsplit."""
    return filterList(lines(text), lambda line: word(words(line), 1) == "TXT" and contains(line, "\"fn="))


def browse(text) -> list[Device]:
    """Every device in a browse transcript, in the order their TXT records came.

    # Examples
    ```osprey
    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Failure(error=message):
                return "error " + message

    def show():
        browse_text = join([
            "_googlecast._tcp                      PTR     Living\\032Room\\032TV._googlecast._tcp",
            "Living\\032Room\\032TV._googlecast._tcp   SRV     0 0 8009 1e2f3a4b-5c6d-7e8f-9a0b-1c2d3e4f5a6b.local. ; Replace with unicast FQDN of target host",
            "Living\\032Room\\032TV._googlecast._tcp   TXT     \\"id=1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b\\" \\"md=Chromecast\\" \\"fn=Living Room TV\\" \\"ca=4101\\"",
            "_googlecast._tcp                      PTR     Kitchen._googlecast._tcp",
            "Kitchen._googlecast._tcp                SRV     0 0 8010 kitchen-cast.local. ; Replace with unicast FQDN of target host",
            "Kitchen._googlecast._tcp                TXT     \\"id=00ff\\" \\"md=Google TV\\" \\"fn=Kitchen\\ TV\\" \\"ca=4101\\"",
            "Loose._googlecast._tcp                  TXT     \\"fn=No SRV record\\"",
        ], "\\n")

        devices = browse(browse_text)
        found = join(mapList(devices, lambda d: f"{d.name} at {d.host}:{d.port}"), "; ")
        print(f"{found}\\nno transcript lists {len(browse(''))} devices")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Living Room TV at 1e2f3a4b-5c6d-7e8f-9a0b-1c2d3e4f5a6b.local:8009; Kitchen TV at kitchen-cast.local:8010
    no transcript lists 0 devices
    ```
"""
    srv = record_lines(text, "SRV")
    named_lines = filterList(txt_lines(text), lambda line: has_srv(srv, word(words(line), 0)))
    return mapList(named_lines, lambda line: device_for(srv, word(words(line), 0), friendly_name(line)))


def named(devices, name) -> Result[Device, str]:
    """The device with this friendly name.

    # Examples
    ```osprey
    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Failure(error=message):
                return "error " + message

    def show():
        devices = [Device(name="Living Room TV", host="living-room.local", port=8009), Device(name="Kitchen TV", host="kitchen-cast.local", port=8010)]
        shown = lambda d: f"{d.host}:{d.port}"
        kitchen = outcome(named(devices, "Kitchen TV"), shown)
        attic = outcome(named(devices, "Attic"), shown)
        print(f"{kitchen}\\n{attic}")
    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ok kitchen-cast.local:8010
    error no Cast device named Attic
    ```
"""
    match listGet(filterList(devices, lambda d: d.name == name), 0):
        case Success(value=device):
            return Success(value=device)
        case Failure:
            return Failure(error=f"no Cast device named {name}")
