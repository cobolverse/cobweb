      *> fails: output
       IDENTIFICATION DIVISION.
       PROGRAM-ID. WAGES.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 HOURS          PIC 99     VALUE 38.
       01 RATE           PIC 99V99  VALUE 17.25.
       01 TAX            PIC 9(4)V99.
       01 PAY            PIC 9(4)V99.
       PROCEDURE DIVISION.
           MOVE 655.5 TO PAY
           MOVE 98.33 TO TAX
           DISPLAY "PAY " PAY
           DISPLAY "TAX " TAX
           STOP RUN.
