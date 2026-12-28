;; osprey: flavor=clojure
;; A walk over data nobody declared a type for: every branch asks the value what
;; it is, with the questions Clojure's core has for that.

(ns describe
  (:require [clojure.string :as str]))

(def order
  {:id 1042
   :customer {:name "Ada Lovelace" :vip? true :email nil}
   :items [{:sku "TEA-01" :qty 2 :price 4.5}
           {:sku "MUG-07" :qty 1 :price 12.25}]
   :tags #{:gift}
   :notes '("ring twice" urgent)
   "legacy key" \x
   :discount (fn [total] (* total 0.9))})

(defn kind [x]
  (cond
    (nil? x) "nothing"
    (boolean? x) "yes or no"
    (string? x) (str "text of " (count x))
    (int? x) (if (neg? x) "negative whole number" "whole number")
    (double? x) "decimal"
    (keyword? x) (str "keyword " (name x))
    (symbol? x) (str "symbol " x)
    (char? x) "character"
    (map? x) (str "map of " (count x))
    (vector? x) (str "vector of " (count x))
    (set? x) (str "set of " (count x))
    (list? x) (str "list of " (count x))
    (fn? x) "function"
    :else "something else"))

(defn show-tree
  ([x] (show-tree 0 "order" x))
  ([depth label x]
   (println (str (str/join (repeat depth "  ")) label ": " (kind x)))
   (cond
     (map? x) (doseq [[k v] x] (show-tree (inc depth) (pr-str k) v))
     (or (sequential? x) (set? x))
     (doseq [[i v] (map-indexed vector x)] (show-tree (inc depth) i v)))))

(defn total [{:keys [items discount]}]
  (let [sum (reduce + (map (fn [{:keys [qty price]}] (* qty price)) items))]
    (discount sum)))

;; Replaces every value `pred` accepts, however deep it is.
(defn walk-replace [pred f x]
  (cond
    (pred x) (f x)
    (map? x) (into {} (for [[k v] x] [k (walk-replace pred f v)]))
    (vector? x) (mapv #(walk-replace pred f %) x)
    (set? x) (set (map #(walk-replace pred f %) x))
    (seq? x) (map #(walk-replace pred f %) x)
    :else x))

(show-tree order)
(println "total" (total order))
(let [shouted (walk-replace string? str/upper-case (dissoc order :discount))]
  (prn (:customer shouted))
  (prn (:notes shouted))
  (println (get-in shouted [:items 0 :sku]) (get shouted "legacy key")))
(println (map kind [1 -1 2.0 "" :a 'b [] {} #{} () nil false inc]))
