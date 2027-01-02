;; A tour of Osprey: functions as handlers, pipelines, vectors and maps. Press Run, then change a line and run it again.
;; The account asks for a line to be shown and an amount to be posted. Its caller decides what both do.
(defn account [emit post]
  (emit "open account")
  (let [after-deposit (post 0 100)
        after-draw (post after-deposit -40)]
    (emit (str "deposit 100  -> balance " after-deposit))
    (emit (str "withdraw 40  -> balance " after-draw))
    after-draw))

(defn real-world []
  (account (fn [line] (println (str "    money " line)))
           (fn [balance amount] (+ balance amount))))

(defn dry-run []
  (account (fn [line] (println (str "    test  [dry-run] " line)))
           (fn [_ _] 0)))

(defn tier [score]
  (cond
    (>= score 200) :epic
    (>= score 50) :solid
    :else :starter))

(def badge {:epic "EPIC" :solid "SOLID" :starter "STARTER"})

;; The sum of the squares of the even numbers below n.
(defn crunch [n]
  (->> (range 1 n) (filter even?) (map (fn [x] (* x x))) (reduce +)))

(def nums [3 1 4 1])
(def scores {"epic" 240 "solid" 80 "starter" 5})
(def who (str "Osprey" " on " "WebAssembly"))
(def rule "--------------------------------------")

(def title "OSPREY -> WebAssembly  ::  language tour
======================================
effects  same logic, two worlds
  World A (real ledger):")

(defn worlds []
  (println title)
  (let [real (real-world)]
    (println "  World B (mock ledger):")
    (println (str "  -> realWorld returned " real ", dryRun returned " (dry-run)))))

(defn -main []
  (worlds)
  (println rule)
  (println (str "pipeline  sum even^2 in [1,40) = " (crunch 40) "  " (badge (tier (crunch 40)))))
  (println (str "list      len " (count nums) ", contains 4 = " (boolean (some #{4} nums)) ", contains 9 = " (boolean (some #{9} nums))))
  (println (str "map       size " (count scores) ", has epic = " (contains? scores "epic")))
  (println (str "tiers     " (badge (tier 240)) " / " (badge (tier 80)) " / " (badge (tier 5))))
  (println rule)
  (println (str "wasm width fixes\n  " who "\n  length = " (count who) "\n  2 * 1500000000 = " (* 2 1500000000))))

(-main)
