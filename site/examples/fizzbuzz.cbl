      *> FizzBuzz: PERFORM VARYING and DIVIDE ... REMAINDER.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. FIZZBUZZ.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 N          PIC 999.
       01 QUOT       PIC 999.
       01 R3         PIC 9.
       01 R5         PIC 9.
       01 N-OUT      PIC ZZ9.
       PROCEDURE DIVISION.
           PERFORM VARYING N FROM 1 BY 1 UNTIL N > 30
               DIVIDE N BY 3 GIVING QUOT REMAINDER R3
               DIVIDE N BY 5 GIVING QUOT REMAINDER R5
               EVALUATE TRUE
                   WHEN R3 = 0 AND R5 = 0
                       DISPLAY "FIZZBUZZ"
                   WHEN R3 = 0
                       DISPLAY "FIZZ"
                   WHEN R5 = 0
                       DISPLAY "BUZZ"
                   WHEN OTHER
                       MOVE N TO N-OUT
                       DISPLAY N-OUT
               END-EVALUATE
           END-PERFORM
           STOP RUN.
