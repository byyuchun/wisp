; Wisp is Lisp for thinking out loud.
(define (factorial n)
  (if (<= n 1)
      1
      (* n (factorial (- n 1)))))

(defmacro (when condition body)
  (list 'if condition body nil))

(when (> (factorial 5) 100)
  (print "five factorial is" (factorial 5)))
