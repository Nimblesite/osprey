;; osprey: flavor=clojure
;; A small calculator: text to tokens, tokens to a nested vector, and a walk that
;; works it out. Numbers, operators, names and brackets.

(ns calc
  (:require [clojure.string :as str]))

(defn digit? [c] (contains? (set "0123456789") c))
(defn letter? [c] (contains? (set "abcdefghijklmnopqrstuvwxyz") c))

(defn tokens [text]
  (loop [chars (seq text) out []]
    (let [c (first chars)]
      (cond
        (nil? c) out
        (= c \space) (recur (next chars) out)
        (digit? c) (let [[digits more] (split-with digit? chars)]
                     (recur (seq more) (conj out (parse-long (apply str digits)))))
        (letter? c) (let [[letters more] (split-with letter? chars)]
                      (recur (seq more) (conj out (keyword (apply str letters)))))
        :else (recur (next chars) (conj out (str c)))))))

(declare expression)

(defn atom-of [[token & more]]
  (cond
    (= token "(") (let [[value [close & left]] (expression more)]
                    (when (not= close ")")
                      (throw (ex-info "Expected )" {:found close})))
                    [value left])
    (= token "-") (let [[value left] (atom-of more)] [[:neg value] left])
    (or (int? token) (keyword? token)) [token more]
    :else (throw (ex-info "Expected a value" {:found token}))))

(defn chain [operand operators tokens]
  (loop [[left tokens] (operand tokens)]
    (if-let [operator (operators (first tokens))]
      (let [[right more] (operand (rest tokens))]
        (recur [[operator left right] more]))
      [left tokens])))

(defn term [tokens] (chain atom-of {"*" :mul "/" :div} tokens))
(defn expression [tokens] (chain term {"+" :add "-" :sub} tokens))

(defn parse [text]
  (let [[tree left] (expression (tokens text))]
    (if (seq left)
      (throw (ex-info "Left over" {:tokens (vec left)}))
      tree)))

(def operations {:add + :sub - :mul * :div quot :neg -})

(defn evaluate [names tree]
  (cond
    (int? tree) tree
    (keyword? tree) (or (names tree)
                        (throw (ex-info (str "Unknown name " (name tree)) {:name tree})))
    :else (let [[operator & operands] tree]
            (apply (operations operator) (map (partial evaluate names) operands)))))

(defn answer [text]
  (try
    (evaluate {:x 7 :y 3} (parse text))
    (catch ArithmeticException e (str "cannot: " (.getMessage e)))
    (catch Exception e (str "error: " (.getMessage e) " " (pr-str (ex-data e))))))

(prn (tokens "2*(x + 10)"))
(prn (parse "1 + 2 * -(3 - x)"))
(doseq [text ["1 + 2 * 3" "(1 + 2) * 3" "10 - 4 - 3" "2*(x + 10) / y" "-x * -y"
              "1 / 0" "1 + z" "(1 + 2" "1 2" "9223372036854775807 + 1" ""]]
  (println (str/join " = " [(pr-str text) (answer text)])))
