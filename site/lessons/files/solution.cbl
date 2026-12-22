       IDENTIFICATION DIVISION.
       PROGRAM-ID. SHOP.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT SALES-FILE ASSIGN TO "sales-file.dat"
               ORGANIZATION IS LINE SEQUENTIAL.
       DATA DIVISION.
       FILE SECTION.
       FD SALES-FILE.
       01 SALES-RECORD   PIC X(14).
       WORKING-STORAGE SECTION.
       01 SALE.
          05 ITEM-NAME   PIC X(10).
          05 ITEM-COUNT  PIC 9(4).
       01 END-FLAG       PIC X     VALUE "N".
          88 END-OF-FILE VALUE "Y".
       01 SALE-COUNT     PIC 999   VALUE 0.
       01 TOTAL-ITEMS    PIC 9(6)  VALUE 0.
       PROCEDURE DIVISION.
           OPEN INPUT SALES-FILE
           PERFORM UNTIL END-OF-FILE
               READ SALES-FILE
                   AT END
                       SET END-OF-FILE TO TRUE
                   NOT AT END
                       MOVE SALES-RECORD TO SALE
                       ADD 1 TO SALE-COUNT
                       ADD ITEM-COUNT TO TOTAL-ITEMS
               END-READ
           END-PERFORM
           CLOSE SALES-FILE
           DISPLAY "SALES " SALE-COUNT
           DISPLAY "ITEMS " TOTAL-ITEMS
           STOP RUN.
