---
layout: page
permalink: /docs/my-first-app/
title: "My first Osprey app: a native JSON command-line tool"
description: "Build a native Osprey command-line tool that loads a JSON file into a typed record with Osprey's built-in Json type, checks every field, updates it and saves it back."
mlTwins: false
tags:
- getting-started
- cli
- json
- records
---

Build a native command-line app that remembers how many times it has run. It loads `first-app.json` into a typed record, checks every field, counts the run and saves the file again.

You don't write a JSON parser or encoder. Osprey has JSON built in: `jsonDecode` turns text into a `Json` value, `jsonEncode` turns a `Json` value back into text, and small readers such as `jsonField` and `jsonInt` pull typed values out. Your code only describes your own data.

You need a working native installation. Complete [Installing Osprey](/docs/installation/) first if `osprey --version` does not work.

## Create the app

Make a directory and an empty Default-flavor source file:

```sh
mkdir my-first-app
cd my-first-app
touch app.osp
```

Add each code block in this guide to `app.osp`, in order.

## Model your data

Describe what the app remembers as a record, and give it a starting value for the first run:

```osprey
type AppState = { title: string, runs: int, tags: List<string> }

fn defaultState() = AppState { title: "My First App", runs: 0, tags: ["cli", "json"] }
```

```typediagram
typeDiagram
type AppState {
  title: String
  runs: Int
  tags: List<String>
}
```

The rest of the program works with `AppState`. JSON appears only where the file is read and written.

## Write it as JSON

Osprey's built-in `Json` type has one case for each kind of JSON value: `JsonNull`, `JsonBool`, `JsonInt`, `JsonFloat`, `JsonString`, `JsonArray` and `JsonObject`. Build the document from the record:

```osprey
fn tagValues(tags, values) -> List<Json> = match tags {
    [] => values
    [head, ...tail] => tagValues(tail, listAppend(values, JsonString(head)))
}

fn toJson(app) = JsonObject([
    JsonMember("title", JsonString(app.title)),
    JsonMember("runs", JsonInt(app.runs)),
    JsonMember("tags", JsonArray(tagValues(app.tags, [])))
])
```

`jsonEncode` turns that value into compact JSON text. It handles quoting and escaping, keeps the fields in the order you wrote them, and returns a `Error` for anything JSON cannot represent, such as a float that is not a number.

## Decode at the boundary

Reading is where things go wrong: the file can hold broken JSON, a missing field or a value of the wrong type. Each reader returns a `Result`, so every one of those cases becomes a clear error instead of a made-up default:

```osprey
fn readTags(items, tags) -> Result<List<string>, string> = match items {
    [] => Success { value: tags }
    [head, ...tail] => match jsonText(head) {
        Error { message: _ } => Error { message: "every tag must be a string" }
        Success { value } => readTags(tail, listAppend(tags, value))
    }
}

fn fromJson(document) = match jsonText(jsonField(document, "title") ?: JsonNull) {
    Error { message: _ } => Error { message: "title must be a string" }
    Success { value: title } => match jsonInt(jsonField(document, "runs") ?: JsonNull) {
        Error { message: _ } => Error { message: "runs must be a whole number" }
        Success { value: runs } => match jsonField(document, "tags") ?: JsonNull {
            JsonArray(items) => match readTags(items, []) {
                Error { message: error } => Error { message: error }
                Success { value: tags } => Success { value: AppState { title: title, runs: runs, tags: tags } }
            }
            _ => Error { message: "tags must be an array" }
        }
    }
}
```

`jsonField` finds a member of an object, `jsonText` and `jsonInt` read a string or a whole number, and `?: JsonNull` turns a missing field into a value the next reader rejects. Matching on `JsonArray(items)` reads the tag list.

## Update and save

Counting the run uses `checkedAdd`, which fails instead of wrapping around if the number ever gets too large. The record is never changed in place; `advance` builds a new one:

```osprey
fn advance(app) = match checkedAdd(app.runs, 1) {
    Error { message: _ } => Error { message: "runs is too large to count further" }
    Success { value: runs } => Success { value: AppState { title: app.title, runs: runs, tags: app.tags } }
}

fn save(path, app) = match jsonEncode(toJson(app)) {
    Error { message: error } => Error { message: error }
    Success { value: text } => writeFile(path, "${text}\n")
}

fn load(path) = match readFile(path) {
    Error { message: _ } => Success { value: defaultState() }
    Success { value: text } => match jsonDecode(text) {
        Error { message: error } => Error { message: error }
        Success { value } => fromJson(value)
    }
}

fn main() = {
    let path = "first-app.json"
    match load(path) {
        Error { message: error } => print("Could not load ${path}: ${error}")
        Success { value } => match advance(value) {
            Error { message: error } => print("Could not update ${path}: ${error}")
            Success { value: next } => match save(path, next) {
                Error { message: error } => print("Could not save ${path}: ${error}")
                Success { value: _ } => print("Run ${next.runs} of ${next.title}, saved to ${path}")
            }
        }
    }
}
```

If `readFile` fails for any reason, the app starts from `defaultState`. A real tool should tell a missing file apart from a permission or disk error.

## Run it twice

Check the program, then run it:

```sh
osprey app.osp --check
osprey app.osp --run
osprey app.osp --run
```

```text
Run 1 of My First App, saved to first-app.json
Run 2 of My First App, saved to first-app.json
```

`first-app.json` now holds:

```json
{"title":"My First App","runs":2,"tags":["cli","json"]}
```

Now break the file on purpose. Change `"runs":2` to `"runs":"two"` and run again:

```text
Could not load first-app.json: runs must be a whole number
```

Replace the whole file with `{oops` and the decoder names the problem:

```text
Could not load first-app.json: jsonDecode: byte 1: expected a string
```

## Next steps

- Add a field to `AppState`, then follow the compiler's errors until `toJson` and `fromJson` handle it.
- For trusted data such as an app's own settings, the [`@osprey/json`](https://packages.ospreylang.dev/) package adds shorter readers that fall back to empty values instead of failing.
