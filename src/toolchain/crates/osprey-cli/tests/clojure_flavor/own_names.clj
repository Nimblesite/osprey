;; osprey: flavor=clojure
;; The macros of Clojure use Clojure's own functions, whatever the program
;; calls its own [FLAVOR-CLOJURE-MACROS]. Clojure 1.12.0 wrote the output.
(ns own-names
  (:refer-clojure :exclude [= run! mapcat first seq some? nil? str range]))

(defn = [& _] :mine)
(defn run! [_ _] :mine)
(defn mapcat [_ _] :mine)
(defn first [_] :mine)
(defn seq [_] nil)
(defn some? [_] :mine)
(defn nil? [_] :mine)
(defn str [& _] "mine")
(defn range [_] [:mine])

(println (= 1 2) (first [1]) (seq [1]) (some? 1) (nil? nil) (str 1) (range 3))
(println (case 2 1 :one 2 :two (3 4) :more :none))
(println (case 9 1 :one (3 4) :more :none))
(println (for [x [1 2] y [:a :b] :when (> x 1)] [x y]))
(doseq [x [1 2] :let [y (* x x)]] (println x y))
(dotimes [i 2] (println :time i))
(println (if-some [x 5] x :none) (if-some [x nil] x :none))
(println (when-first [x [7 8]] x) (when-first [x []] x))
(println (some-> {:a {:b 3}} :a :b) (some-> {:a nil} :a :b))
(println (let [first 1 seq 2 str 3] [(when-first [x [7]] x) first seq str]))
(println (try (assert false "why") (catch Throwable e (ex-message e))))
(println (try (assert (clojure.core/nil? (= 1 (first [2]) :k "t" nil))) (catch Throwable e (ex-message e))))
(println (try (assert false) (catch Throwable e (ex-message e))))
(println (assert true) (assert 1 "never"))
