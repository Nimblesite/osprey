;; Sales in a database. Press Run: the App tab loads these rows into SQLite, where you can query them.
(def sales
  [{:id 1 :product "Espresso" :region "North" :qty 4 :price 18}
   {:id 2 :product "Latte" :region "South" :qty 6 :price 12}
   {:id 3 :product "ColdBrew" :region "East" :qty 3 :price 15}
   {:id 4 :product "Espresso" :region "West" :qty 5 :price 18}
   {:id 5 :product "Drip" :region "North" :qty 8 :price 7}
   {:id 6 :product "Latte" :region "East" :qty 4 :price 12}
   {:id 7 :product "ColdBrew" :region "South" :qty 2 :price 15}
   {:id 8 :product "Drip" :region "West" :qty 10 :price 7}])

(defn insert-line [{:keys [id product region qty price]}]
  (str "INSERT INTO sales VALUES (" id ", '" product "', '" region "', " qty ", " price ");"))

(defn total [measure]
  (reduce + (map measure sales)))

(defn tier [revenue]
  (cond
    (>= revenue 400) "FLAGSHIP"
    (>= revenue 150) "GROWING"
    :else "STARTER"))

(def schema "::OSPREY-STUDIO|1
::DDL
CREATE TABLE sales (
  id      INTEGER PRIMARY KEY,
  product TEXT    NOT NULL,
  region  TEXT    NOT NULL,
  qty     INTEGER NOT NULL,
  price   INTEGER NOT NULL
);
::SEED")

(def queries "::END-SEED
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
FROM sales ORDER BY revenue DESC LIMIT 5;")

(defn metrics []
  (let [revenue (total (fn [sale] (* (:qty sale) (:price sale))))]
    (println (str "::METRIC|total_revenue|" revenue))
    (println (str "::METRIC|total_units|" (total :qty)))
    (println (str "::METRIC|order_count|" (count sales)))
    (println (str "::METRIC|premium_orders|" (count (filter (fn [sale] (>= (:price sale) 15)) sales))))
    (println (str "::METRIC|revenue_tier|" (tier revenue)))))

(defn -main []
  (println schema)
  (doseq [sale sales]
    (println (insert-line sale)))
  (println queries)
  (metrics)
  (println "::END"))

(-main)
