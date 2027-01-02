// osprey: flavor=dart
// Sales in a database. Press Run: the App tab loads these rows into SQLite, where you can query them.
enum Region { north, south, east, west }

class Sale {
  final int id;
  final String product;
  final String region;
  final int qty;
  final int price;
  const Sale({required this.id, required this.product, required this.region, required this.qty, required this.price});
}

String regionName(Region region) => switch (region) {
  Region.north => 'North',
  Region.south => 'South',
  Region.east => 'East',
  Region.west => 'West',
};

String tier(int revenue) => revenue >= 400 ? 'FLAGSHIP' : revenue >= 150 ? 'GROWING' : 'STARTER';

// Osprey compiles a class whose fields change to an effect, and its instances to that effect's handler.
class Db {
  String seed = '';
  int revenue = 0;
  int units = 0;
  int count = 0;
  int premium = 0;

  void record(int id, String product, Region region, int qty, int price) {
    final sale = Sale(id: id, product: product, region: regionName(region), qty: qty, price: price);
    seed = "${seed}INSERT INTO sales VALUES (${sale.id}, '${sale.product}', '${sale.region}', ${sale.qty}, ${sale.price});\n";
    revenue = revenue + sale.qty * sale.price;
    units = units + sale.qty;
    count = count + 1;
    premium = premium + (sale.price >= 15 ? 1 : 0);
  }
}

const schema = '''CREATE TABLE sales (
  id      INTEGER PRIMARY KEY,
  product TEXT    NOT NULL,
  region  TEXT    NOT NULL,
  qty     INTEGER NOT NULL,
  price   INTEGER NOT NULL
);''';

// What the App tab offers as buttons.
const queries = '''::QUERY|revenue_by_region|Revenue by region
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
FROM sales ORDER BY revenue DESC LIMIT 5;''';

String metrics(int revenue, int units, int count, int premium) => '''::METRIC|total_revenue|$revenue
::METRIC|total_units|$units
::METRIC|order_count|$count
::METRIC|premium_orders|$premium
::METRIC|revenue_tier|${tier(revenue)}''';

void main() {
  final db = Db();
  db.record(1, 'Espresso', Region.north, 4, 18);
  db.record(2, 'Latte', Region.south, 6, 12);
  db.record(3, 'ColdBrew', Region.east, 3, 15);
  db.record(4, 'Espresso', Region.west, 5, 18);
  db.record(5, 'Drip', Region.north, 8, 7);
  db.record(6, 'Latte', Region.east, 4, 12);
  db.record(7, 'ColdBrew', Region.south, 2, 15);
  db.record(8, 'Drip', Region.west, 10, 7);
  print('''::OSPREY-STUDIO|1
::DDL
$schema
::SEED
${db.seed}::END-SEED
$queries
${metrics(db.revenue, db.units, db.count, db.premium)}
::END''');
}
