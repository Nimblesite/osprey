# osprey: flavor=python
# Sales in a database. Press Run: the App tab loads these rows into SQLite, where you can query them.
@union
class Region:
    class North:
        pass

    class South:
        pass

    class East:
        pass

    class West:
        pass


class Sale:
    id: int
    product: str
    region: str
    qty: int
    price: int


# The program asks for a sale to be recorded. The handler below decides what that does.
@effect
class Db:
    def record(sale: Sale) -> None: ...


def regionName(region):
    match region:
        case North():
            return "North"
        case South():
            return "South"
        case East():
            return "East"
        case West():
            return "West"


def sale(id, product, region, qty, price):
    return Sale(id=id, product=product, region=regionName(region), qty=qty, price=price)


def books():
    return [
        sale(1, "Espresso", North(), 4, 18),
        sale(2, "Latte", South(), 6, 12),
        sale(3, "ColdBrew", East(), 3, 15),
        sale(4, "Espresso", West(), 5, 18),
        sale(5, "Drip", North(), 8, 7),
        sale(6, "Latte", East(), 4, 12),
        sale(7, "ColdBrew", South(), 2, 15),
        sale(8, "Drip", West(), 10, 7),
    ]


def tier(revenue):
    if revenue >= 400:
        return "FLAGSHIP"
    elif revenue >= 150:
        return "GROWING"
    else:
        return "STARTER"


@handler(Db)
class printed:
    def record(s):
        print(f"INSERT INTO sales VALUES ({s.id}, '{s.product}', '{s.region}', {s.qty}, {s.price});")


def seed():
    forEachList(books(), lambda s: perform(Db.record(s)))


def total(measure):
    return foldList(books(), 0, lambda sum, s: sum + measure(s))


def schema():
    return """::OSPREY-STUDIO|1
::DDL
CREATE TABLE sales (
  id      INTEGER PRIMARY KEY,
  product TEXT    NOT NULL,
  region  TEXT    NOT NULL,
  qty     INTEGER NOT NULL,
  price   INTEGER NOT NULL
);
::SEED"""


def metrics():
    revenue = total(lambda s: s.qty * s.price)
    return f"""::METRIC|total_revenue|{revenue}
::METRIC|total_units|{total(lambda s: s.qty)}
::METRIC|order_count|{listLength(books())}
::METRIC|premium_orders|{total(lambda s: 1 if s.price >= 15 else 0)}
::METRIC|revenue_tier|{tier(revenue)}"""


def queries():
    return """::END-SEED
::QUERY|revenue_by_region|Revenue by region
SELECT region, SUM(qty * price) AS revenue, SUM(qty) AS units
FROM sales GROUP BY region ORDER BY revenue DESC;
::QUERY|top_products|Top products by revenue
SELECT product, SUM(qty) AS units, SUM(qty * price) AS revenue
FROM sales GROUP BY product ORDER BY revenue DESC;
::QUERY|grade_mix|Order grade mix
SELECT CASE WHEN price >= 15 THEN 'Premium'
            WHEN price >= 9  THEN 'Standard'
            ELSE 'Budget' END AS grade,
       COUNT(*) AS orders, SUM(qty * price) AS revenue
FROM sales GROUP BY grade ORDER BY revenue DESC;
::QUERY|big_orders|Biggest orders
SELECT id, product, region, qty, price, qty * price AS revenue
FROM sales ORDER BY revenue DESC LIMIT 5;"""


def main():
    print(schema())
    printed(seed)
    print(queries())
    match attempt(metrics):
        case Success(value=lines):
            print(lines)
        case Error(message=_):
            print("arithmetic fault")
    print("::END")
