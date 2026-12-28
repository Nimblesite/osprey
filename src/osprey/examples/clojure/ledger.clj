;; osprey: flavor=clojure
;; A bank ledger. A transfer that cannot happen throws, and the ledger is as it was.

(ns ledger
  (:require [clojure.string :as str]))

(def accounts
  {"alice" {:balance 100 :history []}
   "bob" {:balance 20 :history []}})

(defn account [ledger owner]
  (or (get ledger owner)
      (throw (ex-info "No such account" {:owner owner}))))

(defn post [ledger owner amount memo]
  (-> ledger
      (update-in [owner :balance] + amount)
      (update-in [owner :history] conj [memo amount])))

(defn transfer [ledger {:keys [from to amount memo] :or {memo "transfer"}}]
  (let [{:keys [balance]} (account ledger from)]
    (account ledger to)
    (when-not (and (int? amount) (pos? amount))
      (throw (ex-info "Not an amount" {:amount amount})))
    (when (< balance amount)
      (throw (ex-info "Not enough money" {:owner from :short (- amount balance)})))
    (-> ledger
        (post from (- amount) memo)
        (post to amount memo))))

(defn try-transfer [ledger order]
  (try
    (let [after (transfer ledger order)]
      (println "ok     " (:from order) "->" (:to order) (:amount order))
      after)
    (catch clojure.lang.ExceptionInfo e
      (println "refused" (ex-message e) (ex-data e))
      ledger)
    (finally
      (println "       " (str/join ", " (sort (keys ledger)))))))

(def orders
  [{:from "alice" :to "bob" :amount 30 :memo "lunch"}
   {:from "bob" :to "carol" :amount 5}
   {:from "bob" :to "alice" :amount 500}
   {:from "bob" :to "alice" :amount "ten"}
   {:from "bob" :to "alice" :amount 50}])

(def closing (reduce try-transfer accounts orders))

(doseq [[owner {:keys [balance history]}] closing]
  (println owner balance)
  (doseq [[memo amount] history]
    (println "  " memo (if (neg? amount) "out" "in") (abs amount))))

(println "money kept?" (= (reduce + (map :balance (vals accounts)))
                          (reduce + (map :balance (vals closing)))))
(println (try (/ 10 0) (catch ArithmeticException e (str "caught: " (.getMessage e)))))
