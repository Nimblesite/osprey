# osprey: flavor=python
# [FFI-MEDIA-RENDER] The Python twin of render.osp: the same steps and answers.


def contents(path):
    match readFile(path):
        case Success(value):
            return value
        case Error(message=e):
            return f"error {e}"


def started(folder, tries):
    match readFile(f"{folder}/started"):
        case Success(value):
            return value
        case Error(message=e):
            if tries == 0:
                return f"never started: {e}"
            else:
                sleep(10)
                return started(folder, wrapSub(tries, 1))


def names(folder):
    match listDir(folder):
        case Success(value):
            return join(listSort(value), " ")
        case Error(message=e):
            return f"error {e}"


def told(result):
    match result:
        case Success(value):
            return f"{value}"
        case Error(message=e):
            return f"error {e}"


def stopped(folder):
    first = mediaUnrender(folder)
    second = mediaUnrender(folder)
    return f"stopped {told(first)} then {told(second)}, {names(folder)}"


def seen(folder):
    ran = started(folder, 1000)
    playlist = contents(f"{folder}/media.m3u8")
    return f"folder {folder}\n{playlist}{ran}{names(folder)}\n"


def rendered(audio):
    match mediaRender(audio):
        case Success(value):
            before = seen(value)
            return before + stopped(value)
        case Error(message=e):
            return f"error {e}"


print(join(mapList(args(), rendered), "\n"))
