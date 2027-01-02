;; Clojure's own functions, as Osprey's Clojure flavor bundles them.
;; `osprey/name` calls the runtime. Sequences are whole lists here, never lazy.

;; Numbers

(defn +
  ([] 0)
  ([a] (osprey/mul a 1))
  ([a b] (osprey/add a b))
  ([a b & more] (reduce + (osprey/add a b) more)))
(defn *
  ([] 1)
  ([a] (osprey/mul a 1))
  ([a b] (osprey/mul a b))
  ([a b & more] (reduce * (osprey/mul a b) more)))
(defn -
  ([a] (osprey/mul a -1))
  ([a b] (osprey/sub a b))
  ([a b & more] (reduce - (osprey/sub a b) more)))
(defn /
  ([a] (osprey/div 1 a))
  ([a b] (osprey/div a b))
  ([a b & more] (reduce / (osprey/div a b) more)))
(defn inc [a] (osprey/add a 1))
(defn dec [a] (osprey/sub a 1))
(defn quot [a b] (osprey/quotient a b))
(defn rem [a b] (osprey/remainder a b))
(defn mod [a b]
  (let [left (osprey/remainder a b)]
    (if (if (osprey/same left 0) true (osprey/equal (osprey/less left 0) (osprey/less b 0)))
      left
      (osprey/add left b))))
(defn <
  ([a] true)
  ([a b] (osprey/less a b))
  ([a b & more] (if (osprey/less a b) (apply < b more) false)))
(defn >
  ([a] true)
  ([a b] (osprey/less b a))
  ([a b & more] (if (osprey/less b a) (apply > b more) false)))
(defn <=
  ([a] true)
  ([a b] (osprey/atMost a b))
  ([a b & more] (if (osprey/atMost a b) (apply <= b more) false)))
(defn >=
  ([a] true)
  ([a b] (osprey/atMost b a))
  ([a b & more] (if (osprey/atMost b a) (apply >= b more) false)))
(defn ==
  ([a] true)
  ([a b] (osprey/same a b))
  ([a b & more] (if (osprey/same a b) (apply == b more) false)))
(defn =
  ([a] true)
  ([a b] (osprey/equal a b))
  ([a b & more] (if (osprey/equal a b) (apply = b more) false)))
(defn not=
  ([a] false)
  ([a b] (not (osprey/equal a b)))
  ([a b & more] (not (apply = a b more))))
(defn zero? [a] (osprey/same a 0))
(defn pos? [a] (osprey/less 0 a))
(defn neg? [a] (osprey/less a 0))
(defn even? [a]
  (if (osprey/isInt a)
    (osprey/same (osprey/remainder a 2) 0)
    (osprey/failWith "IllegalArgumentException" (osprey/str ["Argument must be an integer: " a]))))
(defn odd? [a] (not (even? a)))
(defn max
  ([a] a)
  ([a b] (if (osprey/less b a) a b))
  ([a b & more] (reduce max (max a b) more)))
(defn min
  ([a] a)
  ([a b] (if (osprey/less a b) a b))
  ([a b & more] (reduce min (min a b) more)))
(defn abs [a] (if (osprey/less a 0) (osprey/mul a -1) a))
(defn double [a] (osprey/toDouble a))
(defn float [a] (osprey/toDouble a))
(defn long [a] (osprey/toLong a))
(defn int [a] (osprey/toLong a))
(defn char [a] (osprey/toChar a))
(defn parse-long [text] (osprey/parseLong text))
(defn parse-double [text] (osprey/parseDouble text))
(defn compare [a b] (osprey/order a b))

;; What a value is

(defn nil? [a] (osprey/isNil a))
(defn some? [a] (not (osprey/isNil a)))
(defn not [a] (if a false true))
(defn boolean [a] (if a true false))
(defn true? [a] (osprey/equal a true))
(defn false? [a] (osprey/equal a false))
(defn string? [a] (osprey/isString a))
(defn int? [a] (osprey/isInt a))
(defn integer? [a] (osprey/isInt a))
(defn double? [a] (osprey/isDouble a))
(defn float? [a] (osprey/isDouble a))
(defn number? [a] (or (osprey/isInt a) (osprey/isDouble a)))
(defn pos-int? [a] (and (osprey/isInt a) (osprey/less 0 a)))
(defn neg-int? [a] (and (osprey/isInt a) (osprey/less a 0)))
(defn nat-int? [a] (and (osprey/isInt a) (osprey/atMost 0 a)))
(defn boolean? [a] (osprey/isBoolean a))
(defn keyword? [a] (osprey/isKeyword a))
(defn symbol? [a] (osprey/isSymbol a))
(defn ident? [a] (or (osprey/isKeyword a) (osprey/isSymbol a)))
(defn char? [a] (osprey/isChar a))
(defn vector? [a] (osprey/isVector a))
(defn list? [a] (osprey/isList a))
(defn seq? [a] (osprey/isSeq a))
(defn map? [a] (osprey/isMap a))
(defn set? [a] (osprey/isSet a))
(defn sequential? [a] (or (osprey/isVector a) (osprey/isSeq a)))
(defn associative? [a] (or (osprey/isVector a) (osprey/isMap a)))
(defn coll? [a] (or (sequential? a) (osprey/isMap a) (osprey/isSet a)))
(defn fn? [a] (osprey/isFn a))
(defn ifn? [a]
  (or (osprey/isFn a) (osprey/isKeyword a) (osprey/isSymbol a) (osprey/isMap a) (osprey/isSet a) (osprey/isVector a)))
(defn empty? [a] (osprey/isNil (osprey/seq a)))
(defn not-empty [a] (if (osprey/isNil (osprey/seq a)) nil a))

;; Functions

(defn identity [a] a)
(defn constantly [a] (fn [& _] a))
(defn apply
  ([f args] (osprey/apply f args))
  ([f a args] (osprey/apply f (osprey/cons a args)))
  ([f a b args] (osprey/apply f (osprey/cons a (osprey/cons b args))))
  ([f a b c & more]
   (osprey/apply f (osprey/cons a (osprey/cons b (osprey/cons c (osprey/concat [(butlast more) (last more)])))))))
(defn partial
  ([f] f)
  ([f & held] (fn [& args] (osprey/apply f (osprey/concat [held args])))))
(defn comp
  ([] identity)
  ([f] f)
  ([f g] (fn [& args] (f (osprey/apply g args))))
  ([f g & more] (reduce comp (comp f g) more)))
(defn complement [f] (fn [& args] (not (osprey/apply f args))))
(defn juxt [& fs] (fn [& args] (mapv (fn [f] (osprey/apply f args)) fs)))
(defn fnil
  ([f a] (fn [x & more] (osprey/apply f (osprey/cons (if (osprey/isNil x) a x) more))))
  ([f a b]
   (fn [x y & more]
     (osprey/apply f (osprey/cons (if (osprey/isNil x) a x) (osprey/cons (if (osprey/isNil y) b y) more))))))
(defn every-pred [& preds] (fn [& args] (every? (fn [p] (every? p args)) preds)))
(defn some-fn [& preds]
  (fn [& args]
    (reduce (fn [_ [p a]] (let [got (p a)] (if got (reduced got) got)))
            nil
            (mapcat (fn [p] (osprey/mapSeq (fn [a] [p a]) args)) preds))))

;; Sequences

(defn seq [a] (osprey/seq a))
(defn first [a] (osprey/first a))
(defn rest [a] (osprey/rest a))
(defn next [a] (osprey/next a))
(defn second [a] (osprey/first (osprey/rest a)))
(defn ffirst [a] (osprey/first (osprey/first a)))
(defn cons [item items] (osprey/cons item items))
(defn count [a] (osprey/counted a))
(defn last [a] (osprey/nthOr (osprey/vec a) (osprey/sub (osprey/count a) 1) nil))
(defn butlast [a] (osprey/seq (osprey/takeItems (osprey/sub (osprey/count a) 1) a)))
(defn drop-last
  ([a] (drop-last 1 a))
  ([n a] (osprey/takeItems (osprey/sub (osprey/count a) n) a)))
(defn nth
  ([a index] (osprey/nth a index))
  ([a index other] (osprey/nthOr a index other)))
(defn list [& items] (osprey/listFrom items))
(defn list*
  ([items] (osprey/seq items))
  ([a & more] (osprey/cons a (osprey/apply list* more))))
(defn vector [& items] (osprey/vec items))
(defn vec [a] (osprey/vec a))
(defn conj
  ([] [])
  ([a] a)
  ([a item] (osprey/conj a item))
  ([a item & more] (reduce osprey/conjoin (osprey/conj a item) more)))
(defn osprey/conjoin [a item] (osprey/conj a item))
(defn empty [a]
  (cond (osprey/isVector a) [] (osprey/isMap a) {} (osprey/isSet a) #{} (osprey/isSeq a) () :else nil))
(defn into
  ([] [])
  ([to] to)
  ([to from] (reduce osprey/conjoin to from)))
(defn concat [& parts] (osprey/concat parts))
(defn reverse [a] (osprey/reversed a))
(defn take [n a] (osprey/takeItems n a))
(defn drop [n a] (osprey/dropItems n a))
(defn take-last [n a] (osprey/seq (osprey/dropItems (osprey/sub (osprey/count a) n) a)))
(defn nthrest [a n] (osprey/dropItems n a))
(defn nthnext [a n] (osprey/seq (osprey/dropItems n a)))
(defn split-at [n a] [(osprey/takeItems n a) (osprey/dropItems n a)])
(defn osprey/run-length [pred a]
  (loop [n 0 left (osprey/seq a)]
    (if (and left (pred (osprey/first left))) (recur (osprey/add n 1) (osprey/next left)) n)))
(defn take-while [pred a] (osprey/takeItems (osprey/run-length pred a) a))
(defn drop-while [pred a] (osprey/dropItems (osprey/run-length pred a) a))
(defn split-with [pred a] [(take-while pred a) (drop-while pred a)])
(defn reduce
  ([f a] (osprey/reduceOwn f a))
  ([f start a] (osprey/reduceFrom f start a)))
(defn reduced [a] (osprey/reduced a))
(defn reduced? [a] (osprey/isReduced a))
(defn reduce-kv [f start a]
  (if (osprey/isVector a)
    (osprey/reduceFrom (fn [held index] (f held index (osprey/nth a index))) start (range (osprey/count a)))
    (osprey/reduceFrom (fn [held [key value]] (f held key value)) start a)))
(defn reductions
  ([f a] (if (osprey/seq a) (reductions f (osprey/first a) (osprey/rest a)) (osprey/concat [[(f)]])))
  ([f start a]
   (loop [held start left (osprey/seq a) out [start]]
     (if left
       (let [next-held (f held (osprey/first left))]
         (if (osprey/isReduced next-held)
           (osprey/seq (osprey/conj out (deref next-held)))
           (recur next-held (osprey/next left) (osprey/conj out next-held))))
       (osprey/seq out)))))
(defn deref [a] (osprey/unreduced a))
(defn unreduced [a] (if (osprey/isReduced a) (osprey/unreduced a) a))
(defn osprey/map-all [f parts]
  (loop [index 0 out []]
    (if (every? (fn [part] (osprey/less index (osprey/count part))) parts)
      (recur (osprey/add index 1)
             (osprey/conj out (osprey/apply f (osprey/mapSeq (fn [part] (osprey/nth part index)) parts))))
      (osprey/concat [out]))))
(defn map
  ([f a] (osprey/mapSeq f a))
  ([f a & more] (osprey/map-all f (osprey/mapSeq osprey/items (osprey/cons a more)))))
(defn osprey/items [a] (osprey/vec a))
(defn mapv
  ([f a] (osprey/vec (osprey/mapSeq f a)))
  ([f a & more] (osprey/vec (osprey/apply map (osprey/cons f (osprey/cons a more))))))
(defn map-indexed [f a] (map f (range (osprey/count a)) a))
(defn mapcat
  ([f a] (osprey/concat (osprey/mapSeq f a)))
  ([f a & more] (osprey/concat (osprey/apply map (osprey/cons f (osprey/cons a more))))))
(defn filter [pred a] (osprey/filtered pred a true))
(defn filterv [pred a] (osprey/vec (osprey/filtered pred a true)))
(defn remove [pred a] (osprey/filtered pred a false))
(defn keep [f a] (osprey/kept f a))
(defn keep-indexed [f a] (osprey/kept osprey/kept-as-is (map-indexed f a)))
(defn osprey/kept-as-is [a] a)
(defn run! [f a] (osprey/run f a))
(defn range
  ([to] (osprey/rangeOf 0 to 1))
  ([from to] (osprey/rangeOf from to 1))
  ([from to by] (osprey/rangeOf from to by)))
(defn repeat [n a] (osprey/mapSeq (fn [_] a) (osprey/rangeOf 0 n 1)))
(defn repeatedly [n f] (osprey/mapSeq (fn [_] (f)) (osprey/rangeOf 0 n 1)))
(defn every? [pred a]
  (loop [left (osprey/seq a)]
    (if left (if (pred (osprey/first left)) (recur (osprey/next left)) false) true)))
(defn not-every? [pred a] (not (every? pred a)))
(defn some [pred a]
  (loop [left (osprey/seq a)]
    (if left (let [got (pred (osprey/first left))] (if got got (recur (osprey/next left)))) nil)))
(defn not-any? [pred a] (not (some pred a)))
(defn distinct [a] (osprey/concat [(osprey/setFrom (osprey/seq a))]))
(defn dedupe [a]
  (osprey/concat
   [(reduce (fn [out item]
              (if (and (osprey/seq out) (osprey/equal (last out) item)) out (osprey/conj out item)))
            [] a)]))
(defn distinct? [& items] (osprey/same (osprey/count items) (osprey/count (osprey/setFrom items))))
(defn interleave [& parts] (osprey/concat (osprey/apply map (osprey/cons vector parts))))
(defn interpose [by a]
  (osprey/rest (osprey/concat (osprey/mapSeq (fn [item] [by item]) a))))
(defn osprey/windows [n step pad a whole]
  (loop [left (osprey/seq a) out []]
    (let [part (osprey/takeItems n left)]
      (cond
        (osprey/isNil left) (osprey/concat [out])
        (osprey/same (osprey/count part) n) (recur (osprey/seq (osprey/dropItems step left)) (osprey/conj out part))
        whole (osprey/concat [out])
        :else (recur (if (osprey/isNil pad) (osprey/seq (osprey/dropItems step left)) nil)
                     (osprey/conj out (osprey/takeItems n (osprey/concat [part pad]))))))))
(defn partition
  ([n a] (osprey/windows n n nil a true))
  ([n step a] (osprey/windows n step nil a true))
  ([n step pad a] (osprey/windows n step (osprey/vec pad) a false)))
(defn partition-all
  ([n a] (osprey/windows n n nil a false))
  ([n step a] (osprey/windows n step nil a false)))
(defn partition-by [f a]
  (loop [left (osprey/seq a) out []]
    (if left
      (let [key (f (osprey/first left))
            n (osprey/run-length (fn [item] (osprey/equal key (f item))) left)]
        (recur (osprey/seq (osprey/dropItems n left)) (osprey/conj out (osprey/takeItems n left))))
      (osprey/concat [out]))))
(defn sort
  ([a] (osprey/sorted compare a))
  ([order a] (osprey/sorted order a)))
(defn sort-by
  ([f a] (sort-by f compare a))
  ([f order a] (osprey/sorted (fn [x y] (order (f x) (f y))) a)))
(defn max-key
  ([f a] a)
  ([f a b] (if (osprey/less (f b) (f a)) a b))
  ([f a b & more] (reduce (fn [x y] (max-key f x y)) (max-key f a b) more)))
(defn min-key
  ([f a] a)
  ([f a b] (if (osprey/less (f a) (f b)) a b))
  ([f a b & more] (reduce (fn [x y] (min-key f x y)) (min-key f a b) more)))
(defn flatten [a]
  (if (sequential? a)
    (osprey/concat (osprey/mapSeq (fn [item] (if (sequential? item) (flatten item) [item])) a))
    ()))
(defn tree-seq [branch? children root]
  (osprey/cons root
               (if (branch? root)
                 (osprey/concat (osprey/mapSeq (fn [child] (tree-seq branch? children child)) (children root)))
                 ())))
(defn doall [a] a)
(defn dorun [a] nil)

;; Maps, vectors and sets

(defn get
  ([a key] (osprey/getOr a key nil))
  ([a key other] (osprey/getOr a key other)))
(defn get-in
  ([a path] (reduce (fn [held key] (osprey/getOr held key nil)) a path))
  ([a path other]
   (loop [held a left (osprey/seq path)]
     (cond
       (osprey/isNil left) held
       (osprey/hasEntry held (osprey/first left)) (recur (osprey/getOr held (osprey/first left) nil) (osprey/next left))
       :else other))))
(defn contains? [a key] (osprey/hasKey a key))
(defn find [a key] (if (osprey/hasKey a key) [key (osprey/getOr a key nil)] nil))
(defn assoc
  ([a key value] (osprey/assoc a key value))
  ([a key value & more] (osprey/apply assoc (osprey/cons (osprey/assoc a key value) more))))
(defn assoc-in [a [key & path] value]
  (if path
    (osprey/assoc a key (assoc-in (osprey/getOr a key nil) path value))
    (osprey/assoc a key value)))
(defn update [a key f & args]
  (osprey/assoc a key (osprey/apply f (osprey/cons (osprey/getOr a key nil) args))))
(defn update-in [a [key & path] f & args]
  (if path
    (osprey/assoc a key (osprey/apply update-in (osprey/cons (osprey/getOr a key nil) (osprey/cons path (osprey/cons f args)))))
    (osprey/assoc a key (osprey/apply f (osprey/cons (osprey/getOr a key nil) args)))))
(defn dissoc [a & keys] (reduce (fn [held key] (osprey/dissoc held key)) a keys))
(defn disj [a & items] (reduce (fn [held item] (osprey/disj held item)) a items))
(defn keys [a] (osprey/keys a))
(defn vals [a] (osprey/vals a))
(defn key [pair] (osprey/nth pair 0))
(defn val [pair] (osprey/nth pair 1))
(defn hash-map [& pairs] (osprey/tableOf pairs))
(defn array-map [& pairs] (osprey/tableOf pairs))
(defn hash-set [& items] (osprey/setFrom items))
(defn set [a] (osprey/setFrom a))
(defn zipmap [keys values] (into {} (map vector keys values)))
(defn select-keys [a keys]
  (reduce (fn [out key] (if (osprey/hasKey a key) (osprey/assoc out key (osprey/getOr a key nil)) out)) {} keys))
(defn merge [& maps]
  (if (some identity maps) (reduce (fn [held more] (osprey/conj (if held held {}) more)) maps) nil))
(defn merge-with [f & maps]
  (if (some identity maps)
    (reduce (fn [held more]
              (reduce (fn [out [key value]]
                        (osprey/assoc out key (if (osprey/hasKey out key) (f (osprey/getOr out key nil) value) value)))
                      (if held held {}) more))
            maps)
    nil))
(defn update-vals [a f] (reduce (fn [out [key value]] (osprey/assoc out key (f value))) {} a))
(defn update-keys [a f] (reduce (fn [out [key value]] (osprey/assoc out (f key) value)) {} a))
(defn group-by [f a]
  (reduce (fn [out item]
            (let [key (f item)] (osprey/assoc out key (osprey/conj (osprey/getOr out key []) item))))
          {} a))
(defn frequencies [a]
  (reduce (fn [out item] (osprey/assoc out item (osprey/add (osprey/getOr out item 0) 1))) {} a))
(defn subvec
  ([a from] (osprey/subvec a from (osprey/count a)))
  ([a from to] (osprey/subvec a from to)))
(defn peek [a] (if (osprey/isVector a) (last a) (osprey/first a)))
(defn pop [a]
  (cond
    (osprey/isNil a) nil
    (osprey/isNil (osprey/seq a)) (osprey/failWith "IllegalStateException" "Can't pop empty vector")
    (osprey/isVector a) (osprey/subvec a 0 (osprey/sub (osprey/count a) 1))
    :else (osprey/rest a)))
(defn rseq [a] (osprey/seq (osprey/reversed a)))

;; Text

(defn str [& parts] (osprey/str parts))
(defn pr-str [& values] (osprey/prStr values))
(defn println [& values] (osprey/printLine values))
(defn prn [& values] (osprey/printWritten values))
(defn newline [] (osprey/printLine nil))
(defn name [a] (osprey/nameOf a))
(defn keyword [a] (osprey/keywordOf a))
(defn symbol [a] (osprey/symbolOf a))
(defn subs
  ([text from] (osprey/subText text from (osprey/counted text)))
  ([text from to] (osprey/subText text from to)))
(defn clojure.string/join
  ([parts] (osprey/joined "" parts))
  ([by parts] (osprey/joined by parts)))
(defn clojure.string/upper-case [text] (osprey/upper text))
(defn clojure.string/lower-case [text] (osprey/lower text))
(defn clojure.string/capitalize [text]
  (osprey/str [(osprey/upper (osprey/subText text 0 (min 1 (osprey/count text))))
               (osprey/lower (osprey/subText text (min 1 (osprey/count text)) (osprey/count text)))]))
(defn clojure.string/trim [text] (osprey/trimmed text))
(defn clojure.string/blank? [text] (if (osprey/isNil text) true (osprey/equal (osprey/trimmed text) "")))
(defn clojure.string/includes? [text part] (osprey/includes text part))
(defn clojure.string/starts-with? [text part] (osprey/starts text part))
(defn clojure.string/ends-with? [text part] (osprey/ends text part))
(defn clojure.string/replace [text from to] (osprey/swapped text from to))
(defn clojure.string/reverse [text] (osprey/str (osprey/reversed text)))
(defn clojure.string/split-lines [text] (osprey/splitText text "\n"))

;; clojure.set

(defn clojure.set/union [& sets] (reduce into #{} sets))
(defn clojure.set/intersection
  ([a] a)
  ([a b] (osprey/setFrom (osprey/filtered (fn [item] (osprey/hasKey b item)) a true)))
  ([a b & more] (reduce clojure.set/intersection (clojure.set/intersection a b) more)))
(defn clojure.set/difference
  ([a] a)
  ([a b] (osprey/setFrom (osprey/filtered (fn [item] (osprey/hasKey b item)) a false)))
  ([a b & more] (reduce clojure.set/difference (clojure.set/difference a b) more)))
(defn clojure.set/subset? [a b] (every? (fn [item] (osprey/hasKey b item)) a))
(defn clojure.set/superset? [a b] (every? (fn [item] (osprey/hasKey a item)) b))

;; Errors

(defn ex-info
  ([message data] (osprey/info message data nil))
  ([message data cause] (osprey/info message data cause)))
(defn ex-message [a] (osprey/exMessage a))
(defn ex-data [a] (osprey/exData a))
(defn ex-cause [a] (osprey/exCause a))
(defn osprey/no-match [a] (osprey/noMatch a))
(defn osprey/fail-assert [message] (osprey/failWith "AssertionError" (osprey/str ["Assert failed: " message])))
