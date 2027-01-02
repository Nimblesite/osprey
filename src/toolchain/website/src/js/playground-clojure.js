// The playground's Clojure examples [WASM-BROWSER-COMPILER] [FLAVOR-CLOJURE-BOUNDARY].
export const CLOJURE = [
  { label: "Hello", code: `(defn greet [name]
  (str "Hello, " name "! 40 + 2 = " (+ 40 2)))

(defn -main []
  (println (greet "WebAssembly")))

(-main)
` },
  { label: "Game of Life", code: `;; Conway's Game of Life. The board is the set of living cells.
(def glider #{[1 0] [2 1] [0 2] [1 2] [2 2]})

(defn neighbours [[x y]]
  (for [dx [-1 0 1]
        dy [-1 0 1]
        :when (not= 0 dx dy)]
    [(+ x dx) (+ y dy)]))

(defn step [cells]
  (set (for [[cell n] (frequencies (mapcat neighbours cells))
             :when (or (= n 3) (and (= n 2) (contains? cells cell)))]
         cell)))

(defn row [cells y]
  (apply str (for [x (range 8)] (if (cells [x y]) "# " ". "))))

(defn -main []
  (loop [cells glider, generation 0]
    (when (<= generation 12)
      (when (zero? (rem generation 4))
        (println "Generation" generation)
        (doseq [y (range 7)]
          (println (row cells y))))
      (recur (step cells) (inc generation)))))

(-main)
` },
  { label: "Bank ledger", code: `;; A transfer that cannot happen throws, and the ledger stays as it was.
(def accounts {"alice" 100, "bob" 20})

(defn transfer [ledger {:keys [from to amount]}]
  (let [short (- amount (ledger from))]
    (cond
      (not (contains? ledger to))
      (throw (ex-info "No such account" {:owner to}))

      (pos? short)
      (throw (ex-info "Not enough money" {:owner from :short short}))

      :else
      (-> ledger
          (update from - amount)
          (update to + amount)))))

(defn try-transfer [ledger order]
  (try
    (let [after (transfer ledger order)]
      (println "ok     " order)
      after)
    (catch Exception e
      (println "refused" (ex-message e) (ex-data e))
      ledger)))

(def orders
  [{:from "alice" :to "bob" :amount 30}
   {:from "bob" :to "carol" :amount 5}
   {:from "bob" :to "alice" :amount 500}
   {:from "bob" :to "alice" :amount "ten"}])

(defn -main []
  (let [closing (reduce try-transfer accounts orders)]
    (println closing)
    (println "Money kept?" (= (apply + (vals accounts))
                              (apply + (vals closing))))))

(-main)
` },
  { label: "Any shape of data", code: `;; Nobody declared a type for this order. Each value is asked what it is.
(def order
  {:id 1042
   :customer {:name "Ada Lovelace" :vip? true :email nil}
   :items [{:sku "TEA-01" :qty 2 :price 4.5}
           {:sku "MUG-07" :qty 1 :price 12.25}]
   :tags #{:gift}})

(defn kind [x]
  (cond
    (nil? x) "nothing"
    (boolean? x) "yes or no"
    (string? x) (str "text of " (count x))
    (int? x) "whole number"
    (double? x) "decimal"
    (keyword? x) "keyword"
    (coll? x) (str "collection of " (count x))
    :else "something else"))

(defn show [indent label x]
  (println (str indent label ": " (kind x)))
  (let [deeper (str indent "  ")]
    (cond
      (map? x) (doseq [[k v] x] (show deeper k v))
      (coll? x) (doseq [[i v] (map-indexed vector x)] (show deeper i v)))))

(defn total [{:keys [items]}]
  (reduce + (for [{:keys [qty price]} items] (* qty price))))

(defn -main []
  (show "" "order" order)
  (println "total" (total order)))

(-main)
` },
  { label: "Strong typing", code: `;; A value of the wrong type is refused. It is never turned into another.
(defn attempt [label f]
  (println label "->"
           (try (f)
                (catch Exception e (str "refused: " (ex-message e))))))

;; Ask what a value is, then use it as that.
(defn double-it [x]
  (cond
    (number? x) (* 2 x)
    (string? x) (str x x)
    (vector? x) (mapv double-it x)
    :else (throw (ex-info "Cannot double this" {:value x}))))

(defn -main []
  (attempt "1 + 2.5" #(+ 1 2.5))
  (attempt "1 + \\"x\\"" #(+ 1 "x"))
  (attempt "1 + \\"2\\"" #(+ 1 "2"))
  (attempt "true + 1" #(+ true 1))
  (attempt "nil + 1" #(+ nil 1))
  (attempt "first of 5" #(first 5))

  (println "Is 1 the text \\"1\\"?" (= 1 "1"))
  (println (double-it [21 "ha" [1.5 "ho"]]))
  (attempt "double nil" #(double-it nil)))

(-main)
` },
];
