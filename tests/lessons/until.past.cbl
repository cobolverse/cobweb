      *> fails: output
       IDENTIFICATION DIVISION.
       PROGRAM-ID. SAVINGS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 BALANCE        PIC 9(6)V99  VALUE 1000.00.
       01 RATE           PIC 99V99    VALUE 5.00.
       01 GOAL           PIC 9(6)V99  VALUE 2000.00.
       01 YEARS          PIC 999      VALUE 0.
       01 YEARS-OUT      PIC ZZ9.
       01 BALANCE-OUT    PIC ZZZ,ZZ9.99.
       PROCEDURE DIVISION.
           PERFORM UNTIL BALANCE > GOAL
               COMPUTE BALANCE ROUNDED =
                   BALANCE + BALANCE * RATE / 100
               ADD 1 TO YEARS
           END-PERFORM
           MOVE YEARS TO YEARS-OUT
           MOVE BALANCE TO BALANCE-OUT
           DISPLAY YEARS-OUT " YEARS " BALANCE-OUT
           STOP RUN.
