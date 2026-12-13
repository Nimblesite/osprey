# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Clock
"""UTC timestamps as ISO 8601 text, from Unix milliseconds.

Civil-from-days is Howard Hinnant's public-domain algorithm
(https://howardhinnant.github.io/date_algorithms.html#civil_from_days).
"""

__all__ = ["now"]

DAY_SECONDS = 86400


def two(n):
    return f"0{n}" if n < 10 else f"{n}"


def civil(days):
    """(year, month, day) for days since 1970-01-01, as `YYYY-MM-DD`."""
    z = days + 719468
    era = (z if z >= 0 else z - 146096) // 146097
    doe = z - era * 146097
    yoe = (doe - doe // 1460 + doe // 36524 - doe // 146096) // 365
    doy = doe - (365 * yoe + yoe // 4 - yoe // 100)
    mp = (5 * doy + 2) // 153
    month = mp + 3 if mp < 10 else mp - 9
    year = yoe + era * 400 + (1 if month <= 2 else 0)
    return f"{year}-{two(month)}-{two(doy - (153 * mp + 2) // 5 + 1)}"


def iso(millis):
    """`2026-12-13T07:05:09Z` for `millis` since the Unix epoch."""
    seconds = millis // 1000
    of_day = seconds % DAY_SECONDS
    return f"{civil(seconds // DAY_SECONDS)}T{two(of_day // 3600)}:{two(of_day % 3600 // 60)}:{two(of_day % 60)}Z"


def now():
    """The current UTC time as ISO 8601 text.

    # Examples
    ```osprey native
    def show():
        print(now())

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    """
    return iso(nowUnixMillis())
