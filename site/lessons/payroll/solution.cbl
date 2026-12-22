       IDENTIFICATION DIVISION.
       PROGRAM-ID. PAYROLL.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT TIME-FILE ASSIGN TO "time-file.dat"
               ORGANIZATION IS LINE SEQUENTIAL.
       DATA DIVISION.
       FILE SECTION.
       FD TIME-FILE.
       01 TIME-RECORD    PIC X(16).
       WORKING-STORAGE SECTION.
       01 TIME-CARD.
          05 DEPT        PIC X(4).
          05 WORKER      PIC X(6).
          05 HOURS       PIC 99.
          05 RATE        PIC 99V99.
       01 END-FLAG       PIC X        VALUE "N".
          88 END-OF-FILE VALUE "Y".
       01 LAST-DEPT      PIC X(4)     VALUE SPACES.
       01 PAY            PIC 9(5)V99.
       01 DEPT-TOTAL     PIC 9(6)V99  VALUE 0.
       01 GRAND-TOTAL    PIC 9(6)V99  VALUE 0.
       01 MONEY-OUT      PIC ZZZ,ZZ9.99.
       PROCEDURE DIVISION.
       MAIN-LINE.
           OPEN INPUT TIME-FILE
           PERFORM READ-CARD
           PERFORM UNTIL END-OF-FILE
               IF DEPT NOT = LAST-DEPT
                   PERFORM PRINT-DEPT-TOTAL
                   MOVE DEPT TO LAST-DEPT
               END-IF
               PERFORM PRINT-WORKER
               PERFORM READ-CARD
           END-PERFORM
           PERFORM PRINT-DEPT-TOTAL
           CLOSE TIME-FILE
           MOVE GRAND-TOTAL TO MONEY-OUT
           DISPLAY "ALL DEPARTMENTS " MONEY-OUT
           STOP RUN.
       READ-CARD.
           READ TIME-FILE
               AT END SET END-OF-FILE TO TRUE
               NOT AT END MOVE TIME-RECORD TO TIME-CARD
           END-READ.
       PRINT-WORKER.
           COMPUTE PAY = HOURS * RATE
           ADD PAY TO DEPT-TOTAL
           ADD PAY TO GRAND-TOTAL
           MOVE PAY TO MONEY-OUT
           DISPLAY DEPT "  " WORKER "    " MONEY-OUT.
       PRINT-DEPT-TOTAL.
           IF LAST-DEPT NOT = SPACES
               MOVE DEPT-TOTAL TO MONEY-OUT
               DISPLAY LAST-DEPT "  TOTAL     " MONEY-OUT
               MOVE 0 TO DEPT-TOTAL
           END-IF.
