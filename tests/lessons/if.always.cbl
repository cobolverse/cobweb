      *> fails: output
       IDENTIFICATION DIVISION.
       PROGRAM-ID. OVERTIME-PAY.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 HOURS          PIC 99     VALUE 45.
       01 RATE           PIC 99V99  VALUE 20.00.
       01 OVERTIME       PIC 99     VALUE 0.
       01 PAY            PIC 9(5)V99.
       01 PAY-OUT        PIC ZZ,ZZ9.99.
       PROCEDURE DIVISION.
           IF HOURS > 0
               COMPUTE OVERTIME = HOURS - 40
               COMPUTE PAY ROUNDED =
                   40 * RATE + OVERTIME * RATE * 1.5
           ELSE
               COMPUTE PAY = HOURS * RATE
           END-IF
           MOVE PAY TO PAY-OUT
           DISPLAY "OVERTIME " OVERTIME " PAY " PAY-OUT
           STOP RUN.
