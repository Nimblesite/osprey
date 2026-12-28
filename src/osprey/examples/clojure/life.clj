;; osprey: flavor=clojure
;; Conway's Game of Life on an endless board: the board is the set of living cells.

(ns life)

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

(defn draw [cells width height]
  (doseq [y (range height)]
    (println (apply str (for [x (range width)] (if (cells [x y]) "#" "."))))))

(defn generations [cells n]
  (loop [cells cells
         left n
         seen []]
    (if (zero? left)
      (conj seen cells)
      (recur (step cells) (dec left) (conj seen cells)))))

(def history (generations glider 40))

(doseq [n [0 1 4]]
  (println "generation" n)
  (draw (nth history n) 6 6))

(let [moved (last history)]
  (println "after 40:" (count moved) "cells, first" (first (sort moved)))
  (println "glider again?" (= glider (set (map (fn [[x y]] [(- x 10) (- y 10)]) moved)))))
