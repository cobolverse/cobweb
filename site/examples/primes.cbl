      *> The sieve of Eratosthenes over a 200-entry table.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. PRIMES.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 LIMIT-N     PIC 999 VALUE 200.
       01 SIEVE.
          05 FLAG     PIC 9 OCCURS 200 TIMES.
       01 I           PIC 999.
       01 J           PIC 999.
       01 SQ          PIC 9(6).
       01 FOUND       PIC 999 VALUE 0.
       01 LINE-OUT    PIC X(48) VALUE SPACES.
       01 PTR         PIC 99 VALUE 1.
       01 NUM-3       PIC 999.
       01 TEXT-3      PIC X(3).
       PROCEDURE DIVISION.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > LIMIT-N
               MOVE 1 TO FLAG(I)
           END-PERFORM
           MOVE 0 TO FLAG(1)
           PERFORM VARYING I FROM 2 BY 1 UNTIL I > LIMIT-N
               COMPUTE SQ = I * I
               IF FLAG(I) = 1 AND SQ <= LIMIT-N
                   PERFORM VARYING J FROM SQ BY I UNTIL J > LIMIT-N
                       MOVE 0 TO FLAG(J)
                   END-PERFORM
               END-IF
           END-PERFORM
           DISPLAY "PRIMES UP TO 200"
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > LIMIT-N
               IF FLAG(I) = 1
                   ADD 1 TO FOUND
                   MOVE I TO NUM-3
                   MOVE NUM-3 TO TEXT-3
                   INSPECT TEXT-3 REPLACING LEADING "0" BY " "
                   MOVE TEXT-3 TO LINE-OUT(PTR:3)
                   ADD 4 TO PTR
                   IF PTR > 45
                       DISPLAY LINE-OUT
                       MOVE SPACES TO LINE-OUT
                       MOVE 1 TO PTR
                   END-IF
               END-IF
           END-PERFORM
           IF PTR > 1
               DISPLAY LINE-OUT
           END-IF
           DISPLAY "FOUND " FOUND " PRIMES"
           STOP RUN.
