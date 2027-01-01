---
layout: page
video: first-app
permalink: /docs/my-first-app/
title: "Build your first Osprey app: find your subscriptions"
eleventyComputed:
  title: "{{ (video | video).name }}"
description: "Build a small app in VS Code that reads your bank statement, finds every subscription you pay for and adds up what they cost a year. Every step, with video."
mlTwins: manual
tags: [getting-started, tutorials, video, vscode, csv]
---

{% from "native-capture.njk" import capture %}

Subscriptions are easy to start and easy to forget. In this tutorial you build an app that reads a bank statement, finds every subscription in it and tells you what they cost a year. It takes about 20 minutes, and at the end you can run it on your own statement.

{% videoPlayer video %}

## Step 1: Set up VS Code

1. Install [VS Code](https://code.visualstudio.com/).
2. Open the **Extensions** view, search for **Osprey** and choose **Install**. The extension brings the compiler with it.
3. Osprey also needs `clang` to build native programs. On a Mac, run `xcode-select --install` in a terminal. For Windows and Linux, see [Installing Osprey](/docs/installation/).
4. Make an empty folder called `subscriptions` and open it with **File → Open Folder**. If VS Code asks, choose **Yes, I trust the authors**.

{{ capture("/assets/images/guides/first-app-setup.png", "The Extensions view in VS Code with osprey in the search box. The Osprey extension by Nimblesite is first in the list, and its page has an Install button.", "Search for Osprey and install the one by Nimblesite.", 1440, 810) }}

The screenshots use the Osprey Midnight color theme that comes with the extension. Keep it or pick your own.

## Step 2: Add a bank statement

Most banks let you download your payments as a CSV file: plain text, one payment on each line. Start with this sample. In the **Explorer**, choose **New File**, name it `statement.csv`, paste this in and save it with **Cmd+S** or **Ctrl+S**:

```text
Date,Description,Amount
2026-10-02,Corner Cafe,-6.50
2026-10-03,Netflix,-15.99
2026-10-05,Salary,3200.00
2026-10-08,City Gym,-49.00
2026-10-12,Cloud Storage,-2.99
2026-10-15,Corner Cafe,-11.20
2026-10-21,Meditation App,-12.99
2026-10-28,Supermarket,-84.35
2026-11-03,Netflix,-15.99
2026-11-05,Salary,3200.00
2026-11-08,City Gym,-49.00
2026-11-12,Cloud Storage,-2.99
2026-11-19,Supermarket,-62.10
2026-11-21,Meditation App,-12.99
2026-11-27,Corner Cafe,-6.50
2026-12-03,Netflix,-15.99
2026-12-05,Salary,3200.00
2026-12-08,City Gym,-49.00
2026-12-12,Cloud Storage,-2.99
2026-12-18,Supermarket,-91.75
2026-12-21,Meditation App,-12.99
2026-12-24,Train Tickets,-58.00
```

Each line holds a date, a description and an amount. Money that leaves the account has a minus sign.

{{ capture("/assets/images/guides/first-app-statement.png", "VS Code with statement.csv open: a header line and 22 payments, each with a date, a description and an amount.", "The sample statement in VS Code.", 1440, 810) }}

## Step 3: Read the file

Make a second file, `subscriptions.ospml`, and type the smallest app that does something:

```osprey-ml
main () = match readFile "statement.csv"
    Success text => print text
    Error error => print "Can't read statement.csv: ${error}"
```

- **`main`** is where the program starts.
- **`readFile`** can fail, so it returns a `Result`: `Success` with the text, or `Error` with the reason.
- **`match`** says what to do in each case. The indented lines are the cases.
- The arrow is two characters, `=` and then `>`. This page draws the pair as one arrow, and so do some editors.

Save the file, right-click in the code and choose **Compile and Run Osprey File**.

{{ capture("/assets/images/guides/first-app-run.png", "The editor's right-click menu in VS Code, with Compile and Run Osprey File near the top.", "Right-click in the code to run the app.", 1440, 810) }}

The **Output** panel opens and shows your statement. Your app can read the file.

**Try this:** delete the `Error` line. Osprey underlines the code before you run anything, and the **Problems** panel tells you what is missing: you never said what to do when the file can't be read. Undo with **Cmd+Z** or **Ctrl+Z**, and the error goes away.

{{ capture("/assets/images/guides/first-app-missing.png", "VS Code with the match underlined in red. The Problems panel says: This match on Result has no arm for Error.", "Forget a case, and Osprey tells you which one.", 1440, 810) }}

## Step 4: Turn each line into a payment

Text is hard to add up, so give a payment a shape. Type this **above** `main`:

```osprey-ml
type Payment =
    month : string
    payee : string
    cents : int
```

```typediagram
typeDiagram
type Payment {
  month: String
  payee: String
  cents: Int
}
```

Next, read an amount. Money is safest as a whole number of cents, because whole numbers add up with no rounding errors. Type this below `Payment`:

```osprey-ml
// -15.99 is 1599 cents spent
readCents amount = match split (amount, ".") ?: []
    [whole, decimals] => parseInt (whole + decimals)
    _ => Error(message = "expected an amount like -15.99")
```

`split` cuts `-15.99` at the point into `-15` and `99`. Joined together they make `-1599`, and `parseInt` turns that into a number. Anything with a different shape is an `Error`.

Now read a whole line. Type this below `readCents`:

```osprey-ml
// 2026-10-03,Netflix,-15.99 is 1599 cents spent on Netflix in 2026-10
readPayment line = match split (line, ",") ?: []
    [date, payee, amount] =>
        use month <- andThen (substring (date, 0, 7))
        use cents <- andThen (readCents amount)
        Success(value = Payment(month = month, payee = payee, cents = satSub (0, cents)))
    _ => Error(message = "expected date,description,amount")
```

- `[date, payee, amount]` matches a line with exactly three parts and names them.
- Each **`use`** line does one step that can fail. Its arrow is `<` and then `-`. If it works, you get the value and carry on. If it fails, the function stops there and returns the error.
- `substring (date, 0, 7)` keeps the year and month: `2026-10`.
- `satSub (0, cents)` flips the sign, so money you **spent** becomes a positive number.

To see it work, add a short report above `main`, and make `main` print it. The end of your file now looks like this:

```osprey-ml
report text =
    rows = lines text |> mapList (\line => "${readPayment line}")
    join (rows, "\n")

main () = match readFile "statement.csv"
    Success text => print (report text)
    Error error => print "Can't read statement.csv: ${error}"
```

`|>` is a bar `|` and then `>`. It passes the value on its left to the function on its right, so you read the first line as: take the lines of the text, then turn each one into a payment. Run the app again.

{{ capture("/assets/images/guides/first-app-payments.png", "The Output panel lists each payment as a record with its month, payee and cents. The first row is an Error.", "Each line is now a payment. The first line of the file holds only column names, so it is an Error.", 1440, 810) }}

## Step 5: Find what repeats

What makes a payment a subscription? **The same payee takes the same amount in three different months.** That rule is the heart of the app.

First keep only the money you spent. Type this above `report`:

```osprey-ml
addSpending (payments, line) = match readPayment line
    Success payment => if payment.cents > 0 => listAppend (payments, payment) else payments
    Error _ => payments
```

Two payments are the same bill when the payee and the price match. These two functions find the payments that match a bill, and add a bill to a list only once:

```osprey-ml
sameBill (payments, bill) =
    payments |> filterList (\p => p.payee == bill.payee && p.cents == bill.cents)

addBill (bills, payment) = match sameBill (bills, payment)
    [] => listAppend (bills, payment)
    _ => bills
```

Then count the months a bill turns up in. Two coffees in one month still count as one month:

```osprey-ml
addMonth (months, payment) =
    if listContains (months, payment.month) => months else listAppend (months, payment.month)

monthsPaid (payments, bill) =
    sameBill (payments, bill) |> foldList ([], addMonth) |> listLength
```

`foldList` goes through a list one item at a time and builds up an answer. Here it starts with the empty list `[]` and adds each new month.

Now the rule itself, with the most expensive subscription first:

```osprey-ml
subscriptions payments =
    bills = payments |> foldList ([], addBill)
    repeated = bills |> filterList (\bill => monthsPaid (payments, bill) >= 3)
    repeated |> listSortBy (\(a, b) => satSub (b.cents, a.cents))
```

Replace `report` with one that prints the names it found:

```osprey-ml
report text =
    found = lines text |> foldList ([], addSpending) |> subscriptions
    join (found |> mapList (\bill => bill.payee), "\n")
```

Run it.

{{ capture("/assets/images/guides/first-app-found.png", "The Output panel lists City Gym, Netflix, Meditation App and Cloud Storage.", "Four subscriptions found. The supermarket is not one, because its price changes every time.", 1440, 810) }}

## Step 6: Add up the cost

Turn cents back into an amount people can read, and line the amounts up in a column. Type this above `report`:

```osprey-ml
money cents =
    decimals = padStart ("${cents % 100}", 2, "0") ?: ""
    "${intDiv (cents, 100)}.${decimals}"

row (name, cents) =
    "${padEnd (name, 20, " ") ?: name}${padStart (money cents, 8, " ") ?: money cents}"
```

`padStart` and `padEnd` add spaces until the text is wide enough. `?:` gives a value to use if a step fails.

An app about money should never skip a line without telling you. Add a check for lines it can't read:

```osprey-ml
isUnread line = match readPayment line
    Success _ => false
    Error _ => true
```

Then replace `report` for the last time:

```osprey-ml
report text =
    found = lines text |> foldList ([], addSpending) |> subscriptions
    monthly = found |> foldList (0, \(total, bill) => satAdd (total, bill.cents))
    bills = found |> mapList (\bill => row (bill.payee, bill.cents))
    totals = ["", row ("Every month", monthly), row ("Every year", satMul (monthly, 12))]
    unread = lines text |> filterList isUnread |> mapList (\line => "Not a payment: ${line}")
    join (bills + totals + [""] + unread, "\n")
```

Run it.

{{ capture("/assets/images/guides/first-app-answer.png", "The Output panel lists four subscriptions with their prices, 80.97 every month and 971.64 every year.", "The answer: 971.64 a year.", 1440, 810) }}

```text
City Gym               49.00
Netflix                15.99
Meditation App         12.99
Cloud Storage           2.99

Every month            80.97
Every year            971.64

Not a payment: Date,Description,Amount
```

**Try this:** in `subscriptions`, change `>= 3` to `>= 2` and run it again. Corner Cafe appears, because the same coffee was bought in two months. Three months is the better rule, so change it back.

## Use your own statement

1. Download at least three months of payments from your bank as CSV, and save the file over `statement.csv`.
2. Run the app. Any line it can't read is listed under **Not a payment**.
3. If every line is listed, your bank uses different columns. Change `[date, payee, amount]` in `readPayment` to match them. For a file with the amount before the description, write `[date, amount, payee]`.
4. The app expects dates like `2026-10-03`. If yours look like `03/10/2026`, change `substring (date, 0, 7)` to `substring (date, 3, 10)`, which keeps the month and year.

Your statement stays on your computer: the app reads one file and prints to your screen. A description with a comma in it has too many parts, so that line is listed too.

To run the app without VS Code, install the [command line tools](/docs/installation/#command-line) and use:

```sh
osprey subscriptions.ospml --run
```

## The finished app

```osprey-ml
type Payment =
    month : string
    payee : string
    cents : int

// -15.99 is 1599 cents spent
readCents amount = match split (amount, ".") ?: []
    [whole, decimals] => parseInt (whole + decimals)
    _ => Error(message = "expected an amount like -15.99")

// 2026-10-03,Netflix,-15.99 is 1599 cents spent on Netflix in 2026-10
readPayment line = match split (line, ",") ?: []
    [date, payee, amount] =>
        use month <- andThen (substring (date, 0, 7))
        use cents <- andThen (readCents amount)
        Success(value = Payment(month = month, payee = payee, cents = satSub (0, cents)))
    _ => Error(message = "expected date,description,amount")

addSpending (payments, line) = match readPayment line
    Success payment => if payment.cents > 0 => listAppend (payments, payment) else payments
    Error _ => payments

sameBill (payments, bill) =
    payments |> filterList (\p => p.payee == bill.payee && p.cents == bill.cents)

addBill (bills, payment) = match sameBill (bills, payment)
    [] => listAppend (bills, payment)
    _ => bills

addMonth (months, payment) =
    if listContains (months, payment.month) => months else listAppend (months, payment.month)

monthsPaid (payments, bill) =
    sameBill (payments, bill) |> foldList ([], addMonth) |> listLength

subscriptions payments =
    bills = payments |> foldList ([], addBill)
    repeated = bills |> filterList (\bill => monthsPaid (payments, bill) >= 3)
    repeated |> listSortBy (\(a, b) => satSub (b.cents, a.cents))

money cents =
    decimals = padStart ("${cents % 100}", 2, "0") ?: ""
    "${intDiv (cents, 100)}.${decimals}"

row (name, cents) =
    "${padEnd (name, 20, " ") ?: name}${padStart (money cents, 8, " ") ?: money cents}"

isUnread line = match readPayment line
    Success _ => false
    Error _ => true

report text =
    found = lines text |> foldList ([], addSpending) |> subscriptions
    monthly = found |> foldList (0, \(total, bill) => satAdd (total, bill.cents))
    bills = found |> mapList (\bill => row (bill.payee, bill.cents))
    totals = ["", row ("Every month", monthly), row ("Every year", satMul (monthly, 12))]
    unread = lines text |> filterList isUnread |> mapList (\line => "Not a payment: ${line}")
    join (bills + totals + [""] + unread, "\n")

main () = match readFile "statement.csv"
    Success text => print (report text)
    Error error => print "Can't read statement.csv: ${error}"
```

## Next steps

- [Error handling](/docs/error-handling/) explains `Result`, `match` and `use` in full.
- [Testing](/docs/testing/) shows how to check your own functions.
- [Examples](/docs/examples/) shows what people build with Osprey.

## Video transcript

{% videoTranscript video %}
